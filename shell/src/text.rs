//! Turning the site's stored text into text a terminal can show.
//!
//! The generated JSON holds HTML *entities* rather than plain text: the
//! converter emits `&rsquo;` and `&amp;` for apostrophes and ampersands. The
//! browser used to decode them as a side effect of writing with `innerHTML`,
//! which meant the `tt` terminal printed `&rsquo;` literally.
//!
//! This is a workaround for the producer, not the ideal. Text that needs
//! decoding before it can be displayed is a standing source of bugs: the
//! static site's own display (`fbui.js`) has the same `innerHTML` dependency.
//! The right fix is upstream — have `scripts/zola/build-index-json.py` emit the
//! characters themselves and regenerate the parity reference with
//! `make accept-content`. Until then, decoding here keeps both front doors
//! showing the same thing.
//!
//! So: decode here, once, and let the display write with `textContent`. That
//! keeps the entities rendering correctly and closes the path by which a
//! remote ANSI art file could inject markup.

/// The entities the converter can actually produce, plus the escapes any
/// well-formed HTML text may contain. Numeric references are handled too.
pub const NAMED: [(&str, char); 23] = [
    ("amp", '&'),
    ("lt", '<'),
    ("gt", '>'),
    ("quot", '"'),
    ("apos", '\''),
    ("nbsp", '\u{a0}'),
    // smartypants
    ("lsquo", '\u{2018}'),
    ("rsquo", '\u{2019}'),
    ("ldquo", '\u{201c}'),
    ("rdquo", '\u{201d}'),
    ("ndash", '\u{2013}'),
    ("mdash", '\u{2014}'),
    ("hellip", '\u{2026}'),
    ("times", '\u{d7}'),
    ("deg", '\u{b0}'),
    ("laquo", '\u{ab}'),
    ("raquo", '\u{bb}'),
    ("copy", '\u{a9}'),
    ("reg", '\u{ae}'),
    ("trade", '\u{2122}'),
    ("middot", '\u{b7}'),
    ("bull", '\u{2022}'),
    // The arrows were here once and were removed: nothing in the content emits
    // them, and no font available to the site has a glyph for them, so keeping
    // them promised a character that could not be shown.
    ("dagger", '\u{2020}'),
];

/// Decode HTML entities in `text`.
///
/// Unknown entities are left exactly as they are. Silently dropping an
/// unrecognised one would turn `&notanentity;` into nothing, which is worse
/// than showing it.
pub fn decode_entities(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }

    let bytes: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i] != '&' {
            out.push(bytes[i]);
            i += 1;
            continue;
        }

        // Find the terminating ';' within a sane distance, so prose containing
        // a bare ampersand is not mistaken for the start of an entity.
        let limit = (i + 12).min(bytes.len());
        let end = (i + 1..limit).find(|&j| bytes[j] == ';');

        let decoded = end.and_then(|end| {
            let name: String = bytes[i + 1..end].iter().collect();
            if name.is_empty() {
                None
            } else if let Some(digits) = name.strip_prefix('#') {
                numeric(digits)
            } else {
                NAMED
                    .iter()
                    .find(|(key, _)| *key == name)
                    .map(|(_, ch)| *ch)
            }
        });

        match decoded {
            Some(ch) => {
                out.push(ch);
                // `end` is already an absolute index, so this is not `i += end`.
                i = end.unwrap() + 1;
            }
            None => {
                out.push('&');
                i += 1;
            }
        }
    }

    out
}

/// `&#8217;` and `&#x2019;`. Out-of-range and malformed values are rejected
/// rather than replaced with U+FFFD, which would corrupt the text silently.
fn numeric(digits: &str) -> Option<char> {
    let code = match digits.strip_prefix(['x', 'X']) {
        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
        None => digits.parse::<u32>().ok()?,
    };
    // Surrogates and anything past the last plane are not characters.
    if code == 0 || (0xD800..=0xDFFF).contains(&code) || code > 0x10FFFF {
        return None;
    }
    char::from_u32(code)
}

/// The largest index at or below `max` that is not inside a character.
///
/// `str::floor_char_boundary` is not stable, and the slice a caller makes with
/// it panics if it lands mid-character — which is how a non-ASCII response could
/// take the kernel down. Two commands need this, so it lives here rather than
/// being written twice.
pub fn floor_char_boundary(s: &str, max: usize) -> usize {
    if s.len() <= max {
        return s.len();
    }
    let mut index = max;
    while index > 0 && !s.is_char_boundary(index) {
        index -= 1;
    }
    index
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_without_entities_is_untouched() {
        let text = "nothing to do here";
        assert_eq!(decode_entities(text), text);
    }

    #[test]
    fn the_entities_the_site_actually_produces_are_decoded() {
        // These two are the only ones present in the generated JSON today.
        assert_eq!(decode_entities("We&rsquo;re engineers"), "We’re engineers");
        assert_eq!(decode_entities("this &amp; that"), "this & that");
    }

    #[test]
    fn common_smartypants_entities_are_decoded() {
        assert_eq!(decode_entities("&ldquo;quoted&rdquo;"), "“quoted”");
        assert_eq!(decode_entities("a&mdash;b"), "a—b");
        assert_eq!(decode_entities("wait&hellip;"), "wait…");
        assert_eq!(decode_entities("&lt;tag&gt;"), "<tag>");
    }

    #[test]
    fn numeric_references_are_decoded_in_both_bases() {
        assert_eq!(decode_entities("&#8217;"), "’");
        assert_eq!(decode_entities("&#x2019;"), "’");
        assert_eq!(decode_entities("&#65;"), "A");
    }

    #[test]
    fn a_character_boundary_never_splits_a_character() {
        let text = "日本語のテキスト";
        for max in 0..text.len() {
            let cut = floor_char_boundary(text, max);
            assert!(text.is_char_boundary(cut), "max {} gave {}", max, cut);
            assert!(cut <= max);
        }
    }

    #[test]
    fn a_bare_ampersand_is_left_alone() {
        // Prose contains these. Treating one as an entity start would eat text.
        assert_eq!(decode_entities("this & that"), "this & that");
        assert_eq!(decode_entities("Rock & Roll"), "Rock & Roll");
        assert_eq!(decode_entities("trailing &"), "trailing &");
    }

    #[test]
    fn an_unknown_entity_is_shown_rather_than_dropped() {
        assert_eq!(decode_entities("&notanentity;"), "&notanentity;");
        assert_eq!(decode_entities("&;"), "&;");
    }

    #[test]
    fn an_invalid_numeric_reference_is_left_alone() {
        assert_eq!(decode_entities("&#;"), "&#;");
        assert_eq!(decode_entities("&#xZZ;"), "&#xZZ;");
        // A surrogate is not a character.
        assert_eq!(decode_entities("&#xD800;"), "&#xD800;");
    }

    #[test]
    fn a_very_long_run_without_a_semicolon_is_not_an_entity() {
        let text = "&thisisnotanentityatall";
        assert_eq!(decode_entities(text), text);
    }

    #[test]
    fn a_doubly_encoded_ampersand_decodes_once_only() {
        // Documented limitation, not a bug to fix: "&amp;amp;" means a literal
        // "&amp;" in the source, and decoding it twice loses a layer. HTML has
        // no way to tell the two apart either. The converter encodes once, so
        // this cannot arise from site content — but a second pass must not be
        // added on top of this one.
        let once = decode_entities("&amp;amp;");
        assert_eq!(once, "&amp;");
        // A second pass over the result loses a layer. It must not be added.
        assert_eq!(decode_entities(&once), "&");
    }
}
