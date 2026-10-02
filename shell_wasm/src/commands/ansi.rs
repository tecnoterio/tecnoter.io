//! ANSI art, fetched and stripped in the kernel. It used to be a JavaScript
//! module that escaped HTML, stripped escapes, and printed.

use crate::http;
use crate::rng;
use crate::ui;
use crate::state::SystemState;

const SOURCES: [&str; 6] = [
    "https://raw.githubusercontent.com/lwlsn/ascii-art/master/ansi-art/a-team.ans",
    "https://raw.githubusercontent.com/tehmaze/ansimple/master/examples/logo.ans",
    "https://raw.githubusercontent.com/atdt/ansilove/master/examples/example.ans",
    "https://raw.githubusercontent.com/mnsantos/asciiart/master/test.ans",
    "https://raw.githubusercontent.com/JohnW-CS/ANSI-Art/master/ANSI/JW-LOGO.ANS",
    "https://raw.githubusercontent.com/textfiles/artwork/master/ansi/UNIX.ANS",
];

/// Strip CSI/SGR sequences. The art is printed as text, so colour codes would
/// otherwise show up as literal escape characters.
pub fn strip_escapes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();

    while let Some(ch) = chars.next() {
        if ch != '\u{1b}' {
            out.push(ch);
            continue;
        }
        // Three kinds of sequence, terminated three different ways.
        //
        // ESC ] is an operating-system command — usually a window title — and
        // ESC P is a device control. Both run until BEL or until the string
        // terminator ESC backslash. Only the third kind, ESC [, ends at a final
        // byte in 0x40-0x7e.
        //
        // Handling only ESC [ meant a real .ans file, which nearly always opens
        // with a window title, had that sequence's payload printed as text: the
        // title, followed by an audible bell.
        match chars.peek() {
            Some('[') => {
                chars.next();
                for next in chars.by_ref() {
                    if ('\u{40}'..='\u{7e}').contains(&next) {
                        break;
                    }
                }
            }
            Some(']') | Some('P') | Some('^') | Some('_') | Some('X') => {
                chars.next();
                let mut previous = '\u{0}';
                for next in chars.by_ref() {
                    if previous == '\u{1b}' && next == '\\' {
                        break;
                    }
                    if next == '\u{7}' {
                        break;
                    }
                    previous = next;
                }
            }
            _ => {
                // A two-character escape, or a stray ESC; drop just the ESC.
                chars.next();
            }
        }
    }
    out
}

pub fn handle(state: &SystemState, _args: Vec<&str>) -> String {
    let url = SOURCES[rng::pick(SOURCES.len()).unwrap_or(0)].to_string();
    let debug_mode = state.debug_mode;

    ui::say(&format!("Fetching ANSI art from: {}...", url));

    http::get_text(
        url,
        move |body| {
            // Plain text with a line type, no markup. The display writes with
            // `textContent`, which cannot execute anything, so an art file from
            // a remote host needs no escaping — and no escaping means no chance
            // of forgetting it in a later edit.
            ui::emit(&strip_escapes(&body), "ansi-art");
        },
        move |reason| {
            if debug_mode {
                ui::debug(&format!("ansi: {}", reason));
            }
            ui::emit(&format!("Error fetching ANSI art: {}", reason), "bbs-footer");
        },
    );

    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colour_sequences_are_removed() {
        assert_eq!(strip_escapes("\u{1b}[1;32mHELLO\u{1b}[0m"), "HELLO");
    }

    #[test]
    fn cursor_movement_is_removed() {
        // "a", ESC[2J, "b", ESC[H, "b" -> "abb"
        assert_eq!(strip_escapes("a\u{1b}[2Jb\u{1b}[Hb"), "abb");
    }

    #[test]
    fn art_without_escapes_is_untouched() {
        let art = "░▒▓█\n╔══╗";
        assert_eq!(strip_escapes(art), art);
    }

    #[test]
    fn multibyte_glyphs_survive_stripping() {
        assert_eq!(strip_escapes("░▒▓█"), "░▒▓█");
    }

    #[test]
    fn a_window_title_sequence_is_removed_rather_than_printed() {
        // A real .ans file opens with one of these, so handling only ESC [ left
        // the title printed as text and rang a bell.
        assert_eq!(strip_escapes("\u{1b}]0;Some Title\u{7}ART"), "ART");
        assert_eq!(strip_escapes("\u{1b}]0;Some Title\u{1b}\\ART"), "ART");
    }

    #[test]
    fn a_device_control_sequence_is_removed() {
        assert_eq!(strip_escapes("\u{1b}P1$r0m\u{1b}\\after"), "after");
    }

    #[test]
    fn art_keeps_its_angle_brackets_rather_than_hiding_behind_markup() {
        // A shell that prints text containing "<" must not lose it. The display
        // writes with textContent, so passing it through is both correct and
        // safe — the escaping this used to do was only ever needed because the
        // display used innerHTML.
        assert_eq!(strip_escapes("<div>"), "<div>");
    }
}
