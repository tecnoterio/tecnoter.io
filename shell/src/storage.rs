//! Persistent storage, per target.
//!
//! On the web that is `localStorage`. On a terminal there is none, so files
//! live in a directory. Same interface either way, which is what lets `edit`,
//! `cat` and `ls` work in both places without knowing which they are in.
//!
//! Bodies do **not** live in `SystemState`. State is serialized on every
//! keystroke, so a file in there would be re-serialized constantly. The state
//! carries the *names* — which is all `ls` needs — and bodies are read on
//! demand.

use std::collections::BTreeMap;

/// The prefix that keeps visitor files out of the way of the site's own keys
/// (`tecnoter_mode`, `tecnoter_history`).
pub const PREFIX: &str = "tecnoter_file_";

/// The key a filename maps to in storage.
pub fn key_for(name: &str) -> String {
    format!("{}{}", PREFIX, name)
}

/// The filename a storage key maps to, if it is one of ours.
pub fn name_for(key: &str) -> Option<&str> {
    key.strip_prefix(PREFIX)
}

/// Reject filenames that would escape the storage namespace or the directory.
/// A visitor typing `edit ../../etc/passwd` should get a message, not a file
/// written somewhere else.
pub fn validate(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("filename cannot be empty".to_string());
    }
    // Characters, not bytes. A byte limit refuses a perfectly reasonable name:
    // 40 CJK characters is 120 bytes and was rejected as too long.
    if name.chars().count() > 64 {
        return Err("filename is too long (64 characters)".to_string());
    }
    if name.contains('/') || name.contains('\\') {
        return Err(format!("'{}' contains a path separator", name));
    }
    if name == "." || name == ".." || name.starts_with('.') {
        return Err(format!("'{}' is not a usable filename", name));
    }
    if name.chars().any(|c| c.is_control()) {
        return Err("filename contains control characters".to_string());
    }
    Ok(())
}

// ---------------------------------------------------------------- web

#[cfg(target_arch = "wasm32")]
mod web {
    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok().flatten()
    }

    pub fn list() -> Vec<String> {
        let Some(storage) = storage() else {
            return Vec::new();
        };
        let Ok(length) = storage.length() else {
            return Vec::new();
        };
        let mut names = Vec::new();
        for i in 0..length {
            // localStorage.key returns null past the end, which the length
            // above can still race with if another tab writes.
            let Ok(Some(key)) = storage.key(i) else { continue };
            if let Some(name) = super::name_for(&key) {
                names.push(name.to_string());
            }
        }
        names.sort();
        names
    }

    pub fn read(name: &str) -> Option<String> {
        storage()?.get_item(&super::key_for(name)).ok().flatten()
    }

    pub fn write(name: &str, body: &str) -> Result<(), String> {
        storage()
            .ok_or_else(|| "localStorage is unavailable".to_string())?
            .set_item(&super::key_for(name), body)
            .map_err(|_| "localStorage is full or unavailable".to_string())
    }

    pub fn remove(name: &str) -> Result<(), String> {
        storage()
            .ok_or_else(|| "localStorage is unavailable".to_string())?
            .remove_item(&super::key_for(name))
            .map_err(|_| "could not remove from localStorage".to_string())
    }
}

// ---------------------------------------------------------------- cli

#[cfg(not(target_arch = "wasm32"))]
mod cli {
    use std::path::PathBuf;
    use std::sync::OnceLock;

    /// Where visitor files are kept. Defaults to a dot-directory in the
    /// repository, so a terminal user does not end up with stray files in the
    /// site itself.
    static DIR: OnceLock<PathBuf> = OnceLock::new();

    pub fn set_dir(path: impl Into<PathBuf>) {
        let _ = DIR.set(path.into());
    }

    fn dir() -> PathBuf {
        DIR.get().cloned().unwrap_or_else(|| PathBuf::from(".tt-files"))
    }

    pub fn list() -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(dir()) else {
            return Vec::new();
        };
        let mut names: Vec<String> = entries
            .filter_map(Result::ok)
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| !n.starts_with('.'))
            .collect();
        names.sort();
        names
    }

    pub fn read(name: &str) -> Option<String> {
        std::fs::read_to_string(dir().join(name)).ok()
    }

    pub fn write(name: &str, body: &str) -> Result<(), String> {
        let dir = dir();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        std::fs::write(dir.join(name), body).map_err(|e| e.to_string())
    }

    pub fn remove(name: &str) -> Result<(), String> {
        std::fs::remove_file(dir().join(name)).map_err(|e| e.to_string())
    }

}

#[cfg(target_arch = "wasm32")]
pub use web::{list, read, remove, write};

#[cfg(not(target_arch = "wasm32"))]
pub use cli::{list, read, remove, set_dir, write};

/// Load every stored file into a map. Used by the tests and by the front doors
/// that want to preload rather than read on demand.
#[allow(dead_code)]
pub fn snapshot() -> BTreeMap<String, String> {
    list().into_iter().filter_map(|n| read(&n).map(|b| (n, b))).collect()
}

/// Point the command-line store at a directory that does not exist, so a test
/// sees an empty store.
///
/// Unit tests must not read whatever files happen to be on the machine: `ls` at
/// the root includes the visitor's own files, so a note left behind by a manual
/// run made a listing test fail for a reason that had nothing to do with the
/// code. Set once per test binary, because the directory is a `OnceLock`.
#[cfg(all(test, not(target_arch = "wasm32")))]
pub fn use_empty_store() {
    let path = std::env::temp_dir().join("tecnoter-tests-empty-store");
    let _ = std::fs::remove_dir_all(&path);
    cli::set_dir(path);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_round_trip() {
        assert_eq!(key_for("notes.txt"), "tecnoter_file_notes.txt");
        assert_eq!(name_for(&key_for("notes.txt")), Some("notes.txt"));
    }

    #[test]
    fn a_foreign_key_is_not_ours() {
        assert_eq!(name_for("tecnoter_history"), None);
        assert_eq!(name_for("tecnoter_mode"), None);
    }

    #[test]
    fn plain_filenames_are_accepted() {
        for name in ["notes.txt", "todo", "a-b_c.1"] {
            assert!(validate(name).is_ok(), "{} should be allowed", name);
        }
    }

    #[test]
    fn filenames_that_escape_the_namespace_are_refused() {
        // A visitor typing `edit ../../etc/passwd` gets a message, not a file
        // written outside the storage directory.
        for name in ["../etc/passwd", "a/b", "a\\b", "..", ".", ".hidden", ""] {
            assert!(validate(name).is_err(), "{} should be refused", name);
        }
    }

    #[test]
    fn a_filename_with_a_newline_is_refused() {
        assert!(validate("a\nb").is_err());
    }

    #[test]
    fn an_over_long_filename_is_refused() {
        assert!(validate(&"a".repeat(65)).is_err());
    }

    #[test]
    fn the_length_limit_counts_characters_not_bytes() {
        // 40 CJK characters is 120 bytes. A byte limit called that too long.
        assert!(validate(&"字".repeat(40)).is_ok());
        assert!(validate(&"字".repeat(65)).is_err());
    }
}
