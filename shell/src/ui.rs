//! The only door out of the shell: everything the shell wants to say to the
//! user goes through here, so the display stays in one place.
//!
//! In the browser that is the terminal display. On the command line it is
//! standard output. The kernel should not know which: the host decides.

/// Emit one already-rendered line to the display.
///
/// The text arrives as characters: the converter decodes entities before the
/// JSON is written, so nothing is decoded here.
pub fn emit(text: &str, line_type: &str) {
    crate::host::host().print(text, line_type);
}

/// Emit a regular line.
pub fn say(text: &str) {
    emit(text, "regular");
}

/// Debug logging.
///
/// The caller decides whether this is wanted — every call site is behind the
/// shell's debug flag, so a shell that is not being debugged never reaches it.
pub fn debug(message: &str) {
    crate::host::host().debug(message);
}
