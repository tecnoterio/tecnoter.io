//! The seam between the kernel and whatever is running it.
//!
//! The kernel asks the host for the things only its surroundings can supply:
//! randomness, the time, the visitor's saved files, the network, and a place to
//! put output. In the browser the host is the `tecnoter-web` crate, which asks
//! `Math.random`, `Date`, `localStorage`, `fetch` and the terminal display. On
//! the command line it is `Native` below, which uses the operating system.
//!
//! The kernel never names a browser API. A front door installs its host once,
//! before any command runs; until one is installed the kernel uses `Native`.

use std::sync::OnceLock;

pub trait Host: Sync {
    fn random(&self) -> f64;
    fn now_string(&self) -> String;
    fn date_string(&self) -> String;

    fn store_list(&self) -> Vec<String>;
    fn store_read(&self, name: &str) -> Option<String>;
    fn store_write(&self, name: &str, body: &str) -> Result<(), String>;
    fn store_remove(&self, name: &str) -> Result<(), String>;

    /// Small values the kernel keeps between visits, such as the command history.
    /// Unlike the visitor's files these are not listed or shown to them.
    fn setting_read(&self, key: &str) -> Option<String>;
    fn setting_write(&self, key: &str, value: &str);

    /// Deliver the body or the reason it could not be had, later. Callers rely
    /// on this: `cat` returns "Reading X..." before the body arrives.
    fn get_text(
        &self,
        url: String,
        on_ok: Box<dyn FnOnce(String) + Send>,
        on_err: Box<dyn FnOnce(String) + Send>,
    );

    fn print(&self, text: &str, line_type: &str);
    fn debug(&self, message: &str);
}

static INSTALLED: OnceLock<&'static dyn Host> = OnceLock::new();

/// Make `host` the one the kernel uses. Only the first call has any effect.
pub fn install(host: &'static dyn Host) {
    let _ = INSTALLED.set(host);
}

pub fn host() -> &'static dyn Host {
    match INSTALLED.get() {
        Some(host) => *host,
        None => &FALLBACK,
    }
}

/// What the kernel uses when no front door has installed a host. On the command
/// line that is the operating system; in the browser it is inert, because the
/// browser host is installed before any export can run.
#[cfg(not(target_arch = "wasm32"))]
static FALLBACK: Native = Native;

#[cfg(target_arch = "wasm32")]
static FALLBACK: Inert = Inert;

/// The command line's host: the operating system's clock, randomness, files and
/// standard output.
#[cfg(not(target_arch = "wasm32"))]
pub struct Native;

#[cfg(not(target_arch = "wasm32"))]
impl Host for Native {
    fn random(&self) -> f64 {
        crate::rng::native_random()
    }

    fn now_string(&self) -> String {
        crate::clock::native_now_string()
    }

    fn date_string(&self) -> String {
        crate::clock::native_date_string()
    }

    fn store_list(&self) -> Vec<String> {
        crate::storage::cli::list()
    }

    fn store_read(&self, name: &str) -> Option<String> {
        crate::storage::cli::read(name)
    }

    fn store_write(&self, name: &str, body: &str) -> Result<(), String> {
        crate::storage::cli::write(name, body)
    }

    fn store_remove(&self, name: &str) -> Result<(), String> {
        crate::storage::cli::remove(name)
    }

    fn setting_read(&self, _key: &str) -> Option<String> {
        // A terminal session is one process; nothing outlives it.
        None
    }

    fn setting_write(&self, _key: &str, _value: &str) {}

    fn get_text(
        &self,
        url: String,
        on_ok: Box<dyn FnOnce(String) + Send>,
        on_err: Box<dyn FnOnce(String) + Send>,
    ) {
        crate::http::cli::get_text(url, on_ok, on_err)
    }

    fn print(&self, text: &str, _line_type: &str) {
        // The browser renderers use a line type as a CSS class; on a terminal
        // that would be noise, so only the text is written.
        println!("{}", text);
    }

    fn debug(&self, message: &str) {
        // On a terminal the environment variable gates it, which makes it easy
        // to turn on for a single run without changing anything.
        if std::env::var_os("TECNOTER_DEBUG").is_some() {
            eprintln!("[kernel] {}", message);
        }
    }
}

/// The host that is used when nothing was installed on the web. It has no
/// clock, files or network, so it answers as if there were none. The browser
/// host is installed before any export runs, so this is only a safety net.
#[cfg(target_arch = "wasm32")]
pub struct Inert;

#[cfg(target_arch = "wasm32")]
impl Host for Inert {
    fn random(&self) -> f64 {
        0.0
    }

    fn now_string(&self) -> String {
        String::new()
    }

    fn date_string(&self) -> String {
        String::new()
    }

    fn store_list(&self) -> Vec<String> {
        Vec::new()
    }

    fn store_read(&self, _name: &str) -> Option<String> {
        None
    }

    fn store_write(&self, _name: &str, _body: &str) -> Result<(), String> {
        Err("no storage in this host".to_string())
    }

    fn store_remove(&self, _name: &str) -> Result<(), String> {
        Err("no storage in this host".to_string())
    }

    fn setting_read(&self, _key: &str) -> Option<String> {
        None
    }

    fn setting_write(&self, _key: &str, _value: &str) {}

    fn get_text(
        &self,
        _url: String,
        _on_ok: Box<dyn FnOnce(String) + Send>,
        on_err: Box<dyn FnOnce(String) + Send>,
    ) {
        on_err("no network in this host".to_string());
    }

    fn print(&self, _text: &str, _line_type: &str) {}

    fn debug(&self, _message: &str) {}
}
