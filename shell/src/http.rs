//! One fetch implementation for the whole shell. `cat`, `curl` and `ansi` all
//! need the network; they used to each carry their own copy of the request and
//! error handling, which is how their error wording drifted apart.
//!
//! This is the browser's `fetch`. There is no equivalent on the command line
//! that does not drag in a TLS stack, so the CLI build reports that plainly
//! rather than failing obscurely. See the note in the changelog: reading from
//! `content/` on disk is the obvious fix for that, and is a deliberate fork in
//! `cat` rather than a silent one.

#[cfg(target_arch = "wasm32")]
mod web {
    use wasm_bindgen::prelude::*;
    use wasm_bindgen_futures::JsFuture;
    use web_sys::{Request, RequestInit, RequestMode, Response};

    /// GET `url` and hand the body to `on_ok` when it arrives, or a short reason
    /// to `on_err` when it does not. Callers own their own error wording; this
    /// only reports what happened.
    pub fn get_text<F, G>(url: String, on_ok: F, on_err: G)
    where
        F: FnOnce(String) + 'static,
        G: FnOnce(String) + 'static,
    {
        wasm_bindgen_futures::spawn_local(async move {
            let opts = RequestInit::new();
            opts.set_method("GET");
            opts.set_mode(RequestMode::Cors);

            let request = match Request::new_with_str_and_init(&url, &opts) {
                Ok(r) => r,
                Err(_) => {
                    on_err("invalid request sequence".to_string());
                    return;
                }
            };

            let window = match web_sys::window() {
                Some(w) => w,
                None => {
                    on_err("no window available".to_string());
                    return;
                }
            };

            let resp_value = match JsFuture::from(window.fetch_with_request(&request)).await {
                Ok(v) => v,
                Err(_) => {
                    on_err("network error (CORS?)".to_string());
                    return;
                }
            };

            let resp: Response = match resp_value.dyn_into() {
                Ok(r) => r,
                Err(_) => {
                    on_err("malformed response".to_string());
                    return;
                }
            };

            if !resp.ok() {
                // The URL belongs in the message. "error 404" on its own is
                // unactionable — there is no way to tell which fetch failed.
                on_err(format!("{}: error {}", url, resp.status()));
                return;
            }

            let text = match resp.text() {
                Ok(promise) => match JsFuture::from(promise).await {
                    Ok(v) => v.as_string().unwrap_or_default(),
                    Err(_) => {
                        on_err("failed to read response body".to_string());
                        return;
                    }
                },
                Err(_) => {
                    on_err("failed to read response body".to_string());
                    return;
                }
            };

            on_ok(text);
        });
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod cli {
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
    pub fn get_text<F, G>(url: String, on_ok: F, on_err: G)
    where
        F: FnOnce(String) + Send + 'static,
        G: FnOnce(String) + Send + 'static,
    {
        // Only paths can be served locally. A real URL has no local file, and
        // there is no HTTP client here that would not drag in a TLS stack.
        if url.contains("://") {
            std::thread::spawn(move || {
                on_err(format!(
                    "no network transport in this build ({} not fetched)",
                    url
                ));
            });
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
pub use cli::{flush, get_text, set_local_root};

#[cfg(target_arch = "wasm32")]
pub use web::get_text;
