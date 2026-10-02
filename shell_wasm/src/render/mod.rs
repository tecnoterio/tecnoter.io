//! What draws the screen.
//!
//! Separated from the shell because it is a different job, not because the file
//! count grew. The dependency shape makes it a genuine seam rather than a
//! convention: `grid` depends on nothing in this crate, `screen_api` only on
//! `grid`, and `charset` only on the entity decoder's table. Nothing here knows
//! what a command does, and the shell knows nothing about any of it.
//!
//! What does *not* live here is the rest of the screen's vocabulary — the
//! line types the commands emit, the entity decoding, and the prompt. Those are
//! about content rather than pixels, and the commands produce them, so the
//! commands own them.
//!
//! ## Why the crate is not called what it is called
//!
//! The package is `tecnoter-shell` and this directory was `shell_wasm/`, which
//! is wrong in both directions: most of the shell is not WebAssembly, and it now
//! runs natively on a terminal, and "kernel" was being used in the documentation
//! for the whole crate, which is what made the split invisible. Here the kernel
//! is the command interpreter — `shell.rs` and `commands/` — and that is what the
//! word should mean.

pub mod charset;
pub mod grid;
pub mod screen_api;
