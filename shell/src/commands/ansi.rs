//! ANSI art, fetched and stripped in the kernel. It used to be a JavaScript
//! module that escaped HTML, stripped escapes, and printed.
//!
//! The art is the site's own, in `static/ansi/`, listed in `index.json` by the
//! converter. It used to come from six third-party repositories, and every one of
//! them disappeared, so the command failed for every visitor.

use crate::http;
use crate::rng;
use crate::state::SystemState;
use crate::ui;

/// Strip CSI/SGR sequences. The art is printed as text, so colour codes would
/// otherwise show up as literal escape characters.
/// How long a control sequence may run before it is given up on.
///
/// A truncated or malformed art file can leave a sequence unterminated, and an
/// unbounded scan then consumes the rest of the file without a word. The
/// longest real sequences here — an OSC carrying a window title — run to a few
/// dozen characters, so this only trips on something already broken.
const MAX_SEQUENCE: usize = 128;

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
                let mut budget = MAX_SEQUENCE;
                for next in chars.by_ref() {
                    // Same reasoning as below: a sequence does not span lines, so
                    // a newline means this one was never finished.
                    if next == '\n' {
                        break;
                    }
                    if budget == 0 {
                        break;
                    }
                    budget -= 1;
                    if ('\u{40}'..='\u{7e}').contains(&next) {
                        break;
                    }
                }
            }
            Some(']') | Some('P') | Some('^') | Some('_') | Some('X') => {
                chars.next();
                let mut previous = '\u{0}';
                let mut budget = MAX_SEQUENCE;
                for next in chars.by_ref() {
                    // A newline ends an unterminated sequence. Without this the
                    // scan ran to the end of the file and every remaining line
                    // of art was lost with nothing said about it — a truncated
                    // or malformed download silently becoming an empty one.
                    if next == '\n' {
                        break;
                    }
                    if budget == 0 {
                        break;
                    }
                    budget -= 1;
                    if previous == '\u{1b}' && next == '\\' {
                        break;
                    }
                    if next == '\u{7}' {
                        break;
                    }
                    previous = next;
                }
            }
            Some('(') | Some(')') => {
                // A character-set designation takes an *intermediate* byte and
                // then the name of the set, so ESC ( B is three bytes.
                //
                // The generic branch below drops the ESC and one more
                // character, which consumed the intermediate and left the set
                // name to be printed. Every real .ans file opens by selecting a
                // character set, so the art began with a stray "B".
                chars.next(); // the intermediate byte
                chars.next(); // the name of the set
            }
            _ => {
                // A two-character escape, or a stray ESC; drop just the ESC.
                chars.next();
            }
        }
    }
    out
}

/// Which piece to show: the one named, or a random one. An error names what was
/// asked for, and the pieces there are.
pub fn choose<'a>(
    state: &'a SystemState,
    name: Option<&str>,
) -> Result<&'a crate::state::Art, String> {
    if state.art.is_empty() {
        return Err("ansi: no art in this build".to_string());
    }
    match name {
        Some(wanted) => state
            .art
            .iter()
            .find(|art| art.name.eq_ignore_ascii_case(wanted))
            .ok_or_else(|| {
                let known: Vec<&str> = state.art.iter().map(|a| a.name.as_str()).collect();
                format!(
                    "ansi: {}: no such piece (known: {})",
                    wanted,
                    known.join(", ")
                )
            }),
        None => Ok(&state.art[rng::pick(state.art.len()).unwrap_or(0)]),
    }
}

/// Fetch the piece and print it. Returns the error text if there was nothing to
/// fetch; a failed fetch reports later, from the callback.
pub fn handle(state: &SystemState, args: Vec<&str>) -> Result<String, String> {
    let art = choose(state, args.first().copied())?;
    let url = art.url.clone();
    let debug_mode = state.debug_mode;

    http::get_text(
        url,
        move |body| {
            // Plain text with a line type, no markup. The display writes with
            // `textContent`, which cannot execute anything.
            ui::emit(strip_escapes(&body).trim_end_matches('\n'), "ansi-art");
        },
        move |reason| {
            if debug_mode {
                ui::debug(&format!("ansi: {}", reason));
            }
            crate::shell::defer_status(crate::shell::status::ERROR);
            ui::emit(
                &format!("Error fetching ANSI art: {}", reason),
                "bbs-footer",
            );
        },
    );

    Ok(String::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state_with_art() -> SystemState {
        let mut state = SystemState::default();
        for name in ["crt", "floppy"] {
            state.art.push(crate::state::Art {
                name: name.to_string(),
                url: format!("/ansi/{}.ans", name),
            });
        }
        state
    }

    #[test]
    fn a_named_piece_is_chosen_by_name_whatever_its_case() {
        assert_eq!(
            choose(&state_with_art(), Some("FLOPPY")).unwrap().url,
            "/ansi/floppy.ans"
        );
    }

    #[test]
    fn a_random_piece_is_one_the_site_has() {
        let state = state_with_art();
        let url = &choose(&state, None).unwrap().url;
        assert!(url.starts_with("/ansi/"), "{}", url);
    }

    #[test]
    fn an_unknown_name_lists_the_pieces_there_are() {
        let problem = choose(&state_with_art(), Some("zork")).unwrap_err();
        assert!(
            problem.contains("zork") && problem.contains("crt, floppy"),
            "{}",
            problem
        );
    }

    #[test]
    fn no_art_is_said_plainly() {
        assert_eq!(
            choose(&SystemState::default(), None).unwrap_err(),
            "ansi: no art in this build"
        );
    }

    /// The art is drawn only with characters the terminal font has a glyph for,
    /// so the canvas renderer never draws a missing-glyph box in the middle of it.
    #[test]
    fn the_shipped_art_uses_only_characters_the_font_has() {
        let charset = crate::render::charset::terminal_charset();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../static/ansi");
        let mut checked = 0;
        for entry in std::fs::read_dir(&dir).expect("static/ansi exists") {
            let path = entry.unwrap().path();
            let text = strip_escapes(&std::fs::read_to_string(&path).unwrap());
            for ch in text.chars().filter(|c| *c != '\n') {
                assert!(
                    charset.contains(&ch),
                    "{:?} in {} has no glyph",
                    ch,
                    path.display()
                );
            }
            checked += 1;
        }
        assert!(checked > 0, "no art was checked");
    }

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
    fn a_charset_designation_is_removed_rather_than_printed() {
        // Every real .ans file opens with one of these, so handling only CSI
        // meant the set name was printed as the first line of the art.
        //
        // ESC ( and ESC ) are *intermediate* bytes, so the set name follows
        // and three bytes go in total.
        assert_eq!(strip_escapes("\u{1b}(BART"), "ART");
        assert_eq!(strip_escapes("\u{1b}(0ART"), "ART");
        assert_eq!(strip_escapes("\u{1b})0ART"), "ART");
    }

    #[test]
    fn a_two_byte_escape_leaves_the_next_character_alone() {
        // ESC * and the other set selectors are *final* bytes, so the character
        // after one is content, not part of the sequence.
        assert_eq!(strip_escapes("\u{1b}*ART"), "ART");
    }

    #[test]
    fn an_unterminated_sequence_does_not_eat_the_rest_of_the_file() {
        // A truncated file leaves a sequence unterminated. Unbounded, the scan
        // ran to the end of the input and every remaining line of art was lost
        // with nothing said about it.
        let art = "BEFORE\u{1b}]0;title that never ends\nAFTER";
        let out = strip_escapes(art);
        assert!(out.starts_with("BEFORE"), "{}", out);
        assert!(
            out.contains("AFTER"),
            "the rest of the art was lost: {:?}",
            out
        );
    }

    #[test]
    fn a_real_sequence_is_still_removed_whole() {
        // The bound has to be well clear of anything real, or this fixes the
        // truncation by breaking ordinary art.
        let title = "x".repeat(40);
        assert_eq!(strip_escapes(&format!("\u{1b}]0;{}\u{7}ART", title)), "ART");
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
