//! The shell kernel.
//!
//! Everything that decides something lives here: command parsing, the virtual
//! filesystem, the session state, completion, history. The browser reaches it
//! through the `#[wasm_bindgen]` exports at the bottom of this file; the command
//! line reaches the same modules through `src/bin/tt.rs`. Neither transport is
//! allowed to hold logic of its own.

use serde::{Deserialize, Serialize};

pub mod bbs;
pub mod clock;
pub mod commands;
pub mod completer;
pub mod editor;
pub mod fs;
pub mod host;
pub mod http;
pub mod instruction;
pub mod kernel;
pub mod registry;
pub mod render;
pub mod rng;
pub mod shell;
pub mod state;
pub mod storage;
pub mod text;
pub mod tokenize;
pub mod ui;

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
