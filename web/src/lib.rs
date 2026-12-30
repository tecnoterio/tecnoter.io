//! The browser's front door to the shell kernel.
//!
//! `tecnoter-shell` decides what happens. This crate answers the questions the
//! kernel cannot answer for itself, using the browser: randomness, the time,
//! the visitor's saved files, `fetch`, and the terminal display. It installs
//! that answer once, when the module starts, and exports the kernel's entry
//! points to JavaScript.
//!
//! Nothing here decides anything. If a line of this file has an opinion about
//! a command, it belongs in the kernel.

use js_sys::Promise;
use serde_wasm_bindgen::{from_value, to_value};
use std::cell::RefCell;
use std::rc::Rc;
use tecnoter_shell::host::{self, Host};
use tecnoter_shell::render::{charset, screen_api};
use tecnoter_shell::{kernel, storage, WasmResponse};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{future_to_promise, JsFuture};
use web_sys::{Request, RequestInit, RequestMode, Response};

/// The browser host. A unit struct: everything it needs is in the browser.
struct Web;

static WEB: Web = Web;

/// Runs when the module is instantiated. Installing is idempotent, and the
/// exports install it again: a test harness does not always run this function,
/// and the kernel must never fall back to the inert host by accident.
#[wasm_bindgen(start)]
pub fn start() {
    host::install(&WEB);
}

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = ["window", "terminalUI"])]
    fn print(text: &str, line_type: &str);
}

fn local_storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

/// Settings were stored under these keys before the kernel owned them, so the
/// names stay as they were and a returning visitor keeps their history.
fn setting_key(key: &str) -> String {
    format!("tecnoter_{}", key)
}

/// GET `url` and return its body, or a short reason it could not be had. The
/// reason names the URL, because "error 404" on its own cannot be acted on.
async fn fetch_text(url: &str) -> Result<String, String> {
    let opts = RequestInit::new();
    opts.set_method("GET");
    opts.set_mode(RequestMode::Cors);

    let request = Request::new_with_str_and_init(url, &opts)
        .map_err(|_| "invalid request sequence".to_string())?;
    let window = web_sys::window().ok_or_else(|| "no window available".to_string())?;
    let response_value = JsFuture::from(window.fetch_with_request(&request))
        .await
        .map_err(|_| "network error (CORS?)".to_string())?;
    let response: Response = response_value
        .dyn_into()
        .map_err(|_| "malformed response".to_string())?;
    if !response.ok() {
        return Err(format!("{}: error {}", url, response.status()));
    }
    let promise = response
        .text()
        .map_err(|_| "failed to read response body".to_string())?;
    let body = JsFuture::from(promise)
        .await
        .map_err(|_| "failed to read response body".to_string())?;
    Ok(body.as_string().unwrap_or_default())
}

impl Host for Web {
    fn random(&self) -> f64 {
        js_sys::Math::random()
    }

    fn now_string(&self) -> String {
        js_sys::Date::new_0()
            .to_string()
            .as_string()
            .unwrap_or_default()
    }

    fn date_string(&self) -> String {
        js_sys::Date::new_0()
            .to_date_string()
            .as_string()
            .unwrap_or_default()
    }

    fn store_list(&self) -> Vec<String> {
        let Some(storage) = local_storage() else {
            return Vec::new();
        };
        let Ok(length) = storage.length() else {
            return Vec::new();
        };
        let mut names = Vec::new();
        for i in 0..length {
            // localStorage.key returns null past the end, which the length
            // above can still race with if another tab writes.
            let Ok(Some(key)) = storage.key(i) else {
                continue;
            };
            if let Some(name) = storage::name_for(&key) {
                names.push(name.to_string());
            }
        }
        names.sort();
        names
    }

    fn store_read(&self, name: &str) -> Option<String> {
        local_storage()?
            .get_item(&storage::key_for(name))
            .ok()
            .flatten()
    }

    fn store_write(&self, name: &str, body: &str) -> Result<(), String> {
        local_storage()
            .ok_or_else(|| "localStorage is unavailable".to_string())?
            .set_item(&storage::key_for(name), body)
            .map_err(|_| "localStorage is full or unavailable".to_string())
    }

    fn store_remove(&self, name: &str) -> Result<(), String> {
        local_storage()
            .ok_or_else(|| "localStorage is unavailable".to_string())?
            .remove_item(&storage::key_for(name))
            .map_err(|_| "could not remove from localStorage".to_string())
    }

    fn setting_read(&self, key: &str) -> Option<String> {
        local_storage()?.get_item(&setting_key(key)).ok().flatten()
    }

    fn setting_write(&self, key: &str, value: &str) {
        if let Some(storage) = local_storage() {
            // A full or blocked storage loses the setting, not the session.
            let _ = storage.set_item(&setting_key(key), value);
        }
    }

    fn get_text(
        &self,
        url: String,
        on_ok: Box<dyn FnOnce(String) + Send>,
        on_err: Box<dyn FnOnce(String) + Send>,
    ) {
        // Always late: the callbacks run on a later turn of the event loop, after
        // the caller has returned, as the kernel's contract requires.
        wasm_bindgen_futures::spawn_local(async move {
            match fetch_text(&url).await {
                Ok(text) => on_ok(text),
                Err(reason) => on_err(reason),
            }
        });
    }

    fn print(&self, text: &str, line_type: &str) {
        print(text, line_type);
    }

    fn debug(&self, message: &str) {
        web_sys::console::log_1(&message.into());
    }
}

/// The kernel, as the browser holds it. The state lives in Rust; JavaScript sends
/// a line and gets back the lines to show, and copies the state out only to keep
/// its mirror current.
///
/// The state is shared with the fetch that loads the site's content, which runs
/// after the call that started it has returned.
#[wasm_bindgen]
pub struct Kernel {
    inner: Rc<RefCell<kernel::Kernel>>,
}

#[wasm_bindgen]
impl Kernel {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Kernel {
        host::install(&WEB);
        Kernel {
            inner: Rc::new(RefCell::new(kernel::Kernel::new())),
        }
    }

    /// Run one line. Returns `{ lines, state, handled }`.
    pub fn process_input(&mut self, input: &str) -> JsValue {
        host::install(&WEB);
        let mut kernel = self.inner.borrow_mut();
        let (lines, handled) = kernel.process(input);
        let response = WasmResponse {
            lines,
            state: kernel.state().clone(),
            handled,
        };
        to_value(&response).unwrap()
    }

    /// The whole state, for the browser's mirror. Asked for after content loads.
    pub fn state(&self) -> JsValue {
        to_value(self.inner.borrow().state()).unwrap()
    }

    /// Fetch the site's `index.json` from `url` and load it. The promise resolves
    /// once the content is in the kernel, and rejects with the reason it is not.
    pub fn load_content(&self, url: String) -> Promise {
        let kernel = Rc::clone(&self.inner);
        future_to_promise(async move {
            let text = fetch_text(&url)
                .await
                .map_err(|reason| JsValue::from_str(&reason))?;
            kernel
                .borrow_mut()
                .load_index(&text)
                .map_err(|reason| JsValue::from_str(&reason))?;
            Ok(JsValue::UNDEFINED)
        })
    }

    /// The inline completion shown next to the cursor while typing.
    pub fn suggest(&self, input: &str) -> String {
        self.inner.borrow().suggest(input)
    }

    /// Resolve a Tab press.
    pub fn complete(&self, input: &str, tab_count: i32) -> JsValue {
        to_value(&self.inner.borrow().complete(input, tab_count)).unwrap()
    }

    /// Set the fields named in the object, and leave the rest alone.
    pub fn patch(&mut self, fields: JsValue) -> Result<(), JsValue> {
        host::install(&WEB);
        let fields: serde_json::Value =
            from_value(fields).map_err(|e| JsValue::from_str(&e.to_string()))?;
        self.inner
            .borrow_mut()
            .patch(fields)
            .map_err(|e| JsValue::from_str(&e))
    }
}

// The canvas renderer's front door. Separate from the shell's: the screen is a
// presentation concern and stays out of `SystemState`, which is serialized on
// every keystroke and far too small for a cell grid.

#[wasm_bindgen]
pub fn screen_new(cols: u32, rows: u32) {
    screen_api::screen_new(cols, rows);
}

#[wasm_bindgen]
pub fn screen_resize(cols: u32, rows: u32) {
    screen_api::screen_resize(cols, rows);
}

#[wasm_bindgen]
pub fn screen_write(text: &str) {
    screen_api::screen_write(text);
}

#[wasm_bindgen]
pub fn screen_size() -> Vec<u32> {
    screen_api::screen_size()
}

#[wasm_bindgen]
pub fn screen_cursor() -> Vec<u32> {
    screen_api::screen_cursor()
}

#[wasm_bindgen]
pub fn screen_cells() -> Vec<f32> {
    screen_api::screen_cells()
}

#[wasm_bindgen]
pub fn screen_text() -> String {
    screen_api::screen_text()
}

/// The characters the terminal can display, so the renderer's glyph atlas and
/// the shipped font are both built from the shell's own list rather than
/// hand-written ones that drift.
#[wasm_bindgen]
pub fn terminal_charset() -> Vec<String> {
    charset::terminal_charset()
        .into_iter()
        .map(|c| c.to_string())
        .collect()
}

/// Content characters the terminal draws as a different glyph, as
/// "from\tto" pairs. A canvas has no access to the browser's emoji font, so a
/// telephone and a briefcase become icons rather than disappearing.
#[wasm_bindgen]
pub fn glyph_substitutions() -> Vec<String> {
    charset::substituted()
        .into_iter()
        .map(|(from, to)| format!("{}\t{}", from, to))
        .collect()
}
