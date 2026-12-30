//! The kernel, as an object a front door holds.
//!
//! The state lives here, in Rust, for as long as the front door does. A front
//! door sends a line and gets back the lines to show; it does not send the state
//! along, and it does not keep a copy it has to hand back. The state is copied
//! out only when a front door asks for it, which the browser does after every
//! command so its mirror stays current.
//!
//! The front door also changes some fields itself, for things the kernel does
//! not decide: the terminal's width, the debug switch, the content it fetched at
//! boot. Those go through `patch`, which takes only the fields it is given.

use crate::completer::{self, Completion};
use crate::shell;
use crate::state::SystemState;
use crate::WasmLine;

pub struct Kernel {
    state: SystemState,
}

impl Default for Kernel {
    fn default() -> Self {
        Self::new()
    }
}

impl Kernel {
    /// A kernel with the state a first visit starts from, and the history the
    /// visitor left last time if the host has one.
    pub fn new() -> Self {
        let mut state = SystemState::default();
        state.history = crate::host::host()
            .setting_read("history")
            .and_then(|saved| serde_json::from_str::<Vec<String>>(&saved).ok())
            .unwrap_or_else(|| {
                crate::state::DEFAULT_HISTORY
                    .iter()
                    .map(|line| line.to_string())
                    .collect()
            });
        Self { state }
    }

    /// Load the site's content from its `index.json`, the text the browser
    /// fetched. The posts, pages, socials, fortunes, system information and art
    /// list come from it; anything else in the object is ignored.
    pub fn load_index(&mut self, json: &str) -> Result<(), String> {
        let index: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
        let mut content = serde_json::Map::new();
        for key in ["posts", "pages", "socials", "fortunes", "systemInfo", "art"] {
            if let Some(value) = index.get(key) {
                content.insert(key.to_string(), value.clone());
            }
        }
        self.patch(serde_json::Value::Object(content))
    }

    pub fn state(&self) -> &SystemState {
        &self.state
    }

    /// Run one line. Returns the lines to show, and whether the kernel handled it.
    pub fn process(&mut self, line: &str) -> (Vec<WasmLine>, bool) {
        let result = shell::process_input(std::mem::take(&mut self.state), line);
        self.state = result.next_state;
        (result.lines, result.handled)
    }

    /// The inline completion for `input`.
    pub fn suggest(&self, input: &str) -> String {
        completer::suggest(&self.state, input)
    }

    /// What a Tab press on `input` should do.
    pub fn complete(&self, input: &str, tab_count: i32) -> Completion {
        completer::complete(&self.state, input, tab_count)
    }

    /// Set the fields named in `fields`, leaving the others as they are. A field
    /// the kernel does not have is ignored, so a front door can send a whole
    /// object without filtering it first.
    pub fn patch(&mut self, fields: serde_json::Value) -> Result<(), String> {
        let mut current = serde_json::to_value(&self.state).map_err(|e| e.to_string())?;
        if let (Some(target), Some(changes)) = (current.as_object_mut(), fields.as_object()) {
            for (key, value) in changes {
                target.insert(key.clone(), value.clone());
            }
        }
        self.state = serde_json::from_value(current).map_err(|e| e.to_string())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_command_changes_the_state_the_kernel_keeps() {
        let mut kernel = Kernel::new();
        kernel.process("cd /pages");
        assert_eq!(kernel.state().cwd, "/pages");
    }

    #[test]
    fn a_first_visit_starts_with_the_default_history() {
        assert_eq!(
            Kernel::new().state().history.len(),
            crate::state::DEFAULT_HISTORY.len()
        );
    }

    #[test]
    fn load_index_takes_the_content_and_ignores_the_rest() {
        let mut kernel = Kernel::new();
        kernel
            .load_index(
                r#"{"posts":[{"slug":"a","title":"A","url":"/posts/a/","date":"2026-01-01"}],
                    "pages":[],"socials":[],"fortunes":[],"systemInfo":{"nodeName":"x"},
                    "art":[{"name":"crt","url":"/ansi/crt.ans"}],
                    "tabCount":9}"#,
            )
            .unwrap();
        assert_eq!(kernel.state().posts.len(), 1);
        assert_eq!(kernel.state().system_info.node_name, "x");
        assert_eq!(kernel.state().art.len(), 1);
    }

    #[test]
    fn load_index_refuses_text_that_is_not_json() {
        assert!(Kernel::new().load_index("<html>").is_err());
    }

    #[test]
    fn patch_sets_only_the_fields_it_names() {
        let mut kernel = Kernel::new();
        kernel
            .patch(json!({ "cwd": "/posts", "cols": 100 }))
            .unwrap();
        assert_eq!(kernel.state().cwd, "/posts");
        assert_eq!(kernel.state().cols, 100);
        assert_eq!(kernel.state().current_user, "guest");
    }

    #[test]
    fn patch_ignores_a_field_the_kernel_does_not_have() {
        let mut kernel = Kernel::new();
        kernel
            .patch(json!({ "tabCount": 3, "cwd": "/pages" }))
            .unwrap();
        assert_eq!(kernel.state().cwd, "/pages");
    }

    #[test]
    fn a_patched_login_state_is_seen_by_the_next_line() {
        let mut kernel = Kernel::new();
        kernel.patch(json!({ "loginState": "PROMPT" })).unwrap();
        assert_eq!(kernel.state().login_state, crate::state::LoginState::Prompt);
    }

    #[test]
    fn suggest_uses_the_state_the_kernel_holds() {
        let mut kernel = Kernel::new();
        kernel.patch(json!({ "posts": [{ "slug": "hello", "title": "Hello", "url": "/posts/hello/", "date": "2026-01-03" }] })).unwrap();
        assert_eq!(kernel.state().posts.len(), 1);
        assert_eq!(kernel.suggest("ls /pos"), "ts");
    }
}
