//! The shell kernel.
//!
//! Everything that decides something lives here: command parsing, the virtual
//! filesystem, the session state, completion, history. The browser reaches it
//! through the `#[wasm_bindgen]` exports at the bottom of this file; the command
//! line reaches the same modules through `src/bin/tt.rs`. Neither transport is
//! allowed to hold logic of its own.

use serde::{Deserialize, Serialize};

pub mod state;
pub mod shell;
pub mod commands;
pub mod bbs;
pub mod terminal;
pub mod fs;
pub mod completer;
pub mod http;
pub mod ui;
pub mod rng;
pub mod clock;
pub mod registry;
pub mod tokenize;
pub mod storage;
pub mod editor;
pub mod text;
pub mod grid;
pub mod screen_api;
pub mod charset;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WasmLine {
    pub text: String,
    pub line_type: String, // e.g., "regular", "bbs-border", "bbs-title", "bbs-row", "bbs-footer"
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WasmResponse {
    pub lines: Vec<WasmLine>,
    pub state: state::SystemState,
    pub handled: bool,
}

// The wasm-bindgen exports are the browser's front door. They are compiled out
// everywhere else, so the command line does not pay for them and cannot
// accidentally come to depend on them.
#[cfg(target_arch = "wasm32")]
mod wasm_api {
    use super::*;
    use serde_wasm_bindgen::{from_value, to_value};
    use wasm_bindgen::prelude::*;

    fn read_state(js_state: &JsValue) -> state::SystemState {
        match from_value(js_state.clone()) {
            Ok(s) => s,
            Err(e) => {
                web_sys::console::error_1(
                    &format!("WASM: Critical state deserialization failure: {}", e).into(),
                );
                state::SystemState::default()
            }
        }
    }

    #[wasm_bindgen]
    pub fn process_input(js_state: JsValue, input: &str) -> JsValue {
        let state = read_state(&js_state);
        let result = shell::process_input(state, input);

        let response = WasmResponse {
            lines: result.lines,
            state: result.next_state,
            handled: result.handled,
        };

        to_value(&response).unwrap()
    }

    /// The inline completion shown next to the cursor while typing.
    #[wasm_bindgen]
    pub fn suggest(js_state: JsValue, input: &str) -> String {
        let state = read_state(&js_state);
        completer::suggest(&state, input)
    }

    /// Resolve a Tab press.
    #[wasm_bindgen]
    pub fn complete(js_state: JsValue, input: &str, tab_count: i32) -> JsValue {
        let state = read_state(&js_state);
        to_value(&completer::complete(&state, input, tab_count)).unwrap()
    }
}

#[cfg(target_arch = "wasm32")]
pub use wasm_api::{complete, process_input, suggest};

// The canvas renderer's front door. Separate from the shell's: the screen is a
// presentation concern and stays out of `SystemState`, which is serialized on
// every keystroke and far too small for a cell grid.
#[cfg(target_arch = "wasm32")]
pub use screen_api::{screen_cells, screen_cursor, screen_new, screen_resize, screen_size, screen_text, screen_write};

/// The characters the terminal can display, so the renderer's glyph atlas and
/// the shipped font are both built from the shell's own list rather than
/// hand-written ones that drift.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn terminal_charset() -> Vec<String> {
    charset::terminal_charset()
        .into_iter()
        .map(|c| c.to_string())
        .collect()
}

/// Content characters the terminal draws as a different glyph, as
/// "from\tto" pairs. A canvas has no access to the browser's emoji font, so a
/// telephone and a briefcase become icons rather than disappearing.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn glyph_substitutions() -> Vec<String> {
    charset::substituted()
        .into_iter()
        .map(|(from, to)| format!("{}\t{}", from, to))
        .collect()
}
