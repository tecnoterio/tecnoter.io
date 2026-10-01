use crate::http;
use crate::ui;
use crate::state::SystemState;

/// Longest body shown before truncating, so a stray binary response cannot
/// lock up the display.
const MAX_BODY: usize = 2000;

pub fn handle(state: &SystemState, args: Vec<&str>) -> String {
    if args.is_empty() {
        return "Usage: curl [url]".to_string();
    }

    let url = args[0].to_string();
    let debug_mode = state.debug_mode;

    http::get_text(
        url.clone(),
        move |body| {
            if body.len() > MAX_BODY {
                let cut = floor_char_boundary(&body, MAX_BODY);
                ui::say(&format!("{}... [TRUNCATED]", &body[..cut]));
            } else {
                ui::say(&body);
            }
        },
        move |reason| {
            if debug_mode {
                ui::debug(&format!("curl: {}", reason));
            }
            ui::say(&format!("curl: {}", reason));
        },
    );

    // Return immediately so the prompt is usable while the fetch is in flight.
    "Establishing uplink...".to_string()
}

/// A byte index that is not mid-character, so slicing cannot panic on the
/// non-ASCII content `curl` can legitimately return.
fn floor_char_boundary(s: &str, max: usize) -> usize {
    if s.len() <= max {
        return s.len();
    }
    let mut idx = max;
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncation_does_not_split_a_multibyte_character() {
        let text = "日本語のテキスト";
        let cut = floor_char_boundary(text, 5);
        assert!(text.is_char_boundary(cut));
        assert!(cut <= 5);
    }

    #[test]
    fn a_short_body_is_left_alone() {
        assert_eq!(floor_char_boundary("abc", 10), 3);
    }
}
