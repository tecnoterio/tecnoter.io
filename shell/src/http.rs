//! One fetch implementation for the whole shell. `cat`, `curl` and `ansi` all
//! need the network; they used to each carry their own copy of the request and
//! error handling, which is how their error wording drifted apart.
//!
//! The browser host fetches over HTTP. The command line has no network stack
//! that does not drag in TLS, so it reads the built site from disk instead, and
//! reports plainly when asked for a real URL. See the note in the changelog:
//! reading from `content/` on disk is the obvious fix for that, and is a
//! deliberate fork in `cat` rather than a silent one.

/// GET `url` and hand the body to `on_ok` when it arrives, or a short reason to
/// `on_err` when it does not. Callers own their own error wording; this only
/// reports what happened. Returns at once: the outcome comes later.
pub fn get_text<F, G>(url: String, on_ok: F, on_err: G)
where
    F: FnOnce(String) + Send + 'static,
    G: FnOnce(String) + Send + 'static,
{
    crate::host::host().get_text(url, Box::new(on_ok), Box::new(on_err));
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod cli {
    use std::path::{Path, PathBuf};
    use std::sync::{Mutex, OnceLock};

    /// Where the built site lives, so a command-line `cat` can read the same
    /// file the browser would have fetched over the network.
    ///
    /// Deliberately *not* a second implementation of `cat`. The browser fetches
    /// `<url>/index.json`; this reads that exact file from disk. The Markdown
    /// to-plaintext rules live in `scripts/zola/build-index-json.py` and are not
    /// duplicated here, so the two cannot drift.
    static ROOT: OnceLock<PathBuf> = OnceLock::new();

    /// In-flight local reads. The browser has an event loop to come back to; a
    /// terminal has to be told to wait, or `tt "cat bio"` exits before the body
    /// it asked for has been read.
    static PENDING: Mutex<Vec<std::thread::JoinHandle<()>>> = Mutex::new(Vec::new());

    /// Point the local transport at a built site. Called once by `tt`; a caller
    /// that never sets it gets relative paths, which is what you want when
    /// running from the repository root.
    pub fn set_local_root(path: impl Into<PathBuf>) {
        let _ = ROOT.set(path.into());
    }

    fn root() -> PathBuf {
        ROOT.get().cloned().unwrap_or_else(|| PathBuf::from("."))
    }

    /// The contract every caller is written against: return immediately and
    /// report the outcome later. `cat` prints "Reading X..." from its return
    /// value and the body from the callback, so a callback that fired inline
    /// would print the outcome first.
    pub fn get_text(
        url: String,
        on_ok: Box<dyn FnOnce(String) + Send>,
        on_err: Box<dyn FnOnce(String) + Send>,
    ) {
        // Only paths can be served locally. A real URL has no local file, and
        // there is no HTTP client here that would not drag in a TLS stack.
        // Recorded in PENDING like a local read: `tt` waits for every pending
        // read, and this one has to be waited for too, or the process exits before
        // the reason is printed and before the status is recorded.
        if url.contains("://") {
            let handle = std::thread::spawn(move || {
                on_err(format!(
                    "no network transport in this build ({} not fetched)",
                    url
                ));
            });
            if let Ok(mut pending) = PENDING.lock() {
                pending.push(handle);
            }
            return;
        }

        let relative = url.trim_start_matches('/').to_string();
        let path = root().join(&relative);

        let handle = std::thread::spawn(move || match read(&path) {
            Ok(body) => on_ok(body),
            Err(reason) => on_err(format!("{}: {}", relative, reason)),
        });

        if let Ok(mut pending) = PENDING.lock() {
            pending.push(handle);
        }
    }

    /// Wait for every local read to finish. Callers do this after a line, so
    /// that output arrives in the order the commands were given.
    pub fn flush() {
        loop {
            let handles = match PENDING.lock() {
                Ok(mut pending) if !pending.is_empty() => std::mem::take(&mut *pending),
                _ => return,
            };
            for handle in handles {
                let _ = handle.join();
            }
        }
    }

    fn read(path: &Path) -> Result<String, String> {
        if !path.is_file() {
            return Err("no such file (build the site first, or pass --state)".to_string());
        }
        std::fs::read_to_string(path).map_err(|e| e.to_string())
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use cli::{flush, set_local_root};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fetch_of_a_url_is_waited_for_before_the_process_can_exit() {
        // `tt` calls flush after each line. A URL has no local file, so its failure
        // is reported from a thread, and that thread must be one flush waits for.
        let (tx, rx) = std::sync::mpsc::channel();
        get_text(
            "https://example.invalid/x".to_string(),
            |_| {},
            move |reason| {
                let _ = tx.send(reason);
            },
        );
        cli::flush();
        let reason = rx
            .try_recv()
            .expect("flush returned before the failure was reported");
        assert!(reason.contains("no network transport"), "{}", reason);
    }
}
