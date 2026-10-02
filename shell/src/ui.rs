//! The only door out of the shell: everything the shell wants to say to the
//! user goes through here, so the display stays in one place.
//!
//! In the browser that is the terminal display. On the command line it is
//! standard output. The kernel should not know which.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = ["window", "terminalUI"])]
    fn print(text: &str, line_type: &str);
}

/// Emit one already-rendered line to the display.
///
/// Entities are decoded here rather than in `shell::process_input`, because
/// this is the only door out: `cat` and `bat` render their bodies from a fetch
/// callback, so decoding the return value alone left `&rsquo;` on screen in
/// both front doors.
pub fn emit(text: &str, line_type: &str) {
    let text = crate::text::decode_entities(text);
    #[cfg(target_arch = "wasm32")]
    print(&text, line_type);

    #[cfg(not(target_arch = "wasm32"))]
    {
        // The browser renderers use a line type as a CSS class; on a terminal
        // that would be noise, so only the text is written.
        let _ = line_type;
        println!("{}", text);
    }
}

/// Emit a regular line.
pub fn say(text: &str) {
    emit(text, "regular");
}

/// Debug logging.
///
/// The caller decides whether this is wanted — every call site is behind the
/// shell's debug flag, so a shell that is not being debugged never reaches it.
/// On a terminal the environment variable gates it as well, which makes it
/// easy to turn on for a single run without changing anything.
pub fn debug(message: &str) {
    #[cfg(target_arch = "wasm32")]
    web_sys::console::log_1(&message.into());

    #[cfg(not(target_arch = "wasm32"))]
    if std::env::var_os("TECNOTER_DEBUG").is_some() {
        eprintln!("[kernel] {}", message);
    }
}
