//! The characters the terminal can display.
//!
//! This exists because the glyph atlas and the text can disagree, and they
//! did: the atlas was a hand-written list in the renderer, the decoder in
//! `text.rs` could emit any character in its own table, and the site's own
//! content used three characters neither had thought about. An em dash from a
//! page rendered as a placeholder.
//!
//! So the list lives here, next to the decoder, and the renderer is handed it.
//! One source, so the two cannot drift — and a test below asserts the decoder's
//! output is covered, so adding a new entity forces a decision about it.

use crate::text::NAMED;

/// Characters used by the terminal's own art, named so a change of producer is
/// traceable. These do not come from content; they come from the built-in
/// screens.
const ART: &[char] = &[
    // Block elements, from the `matrix tecnoter` charset and `cowsay`.
    '░',
    '▒',
    '▓',
    '█',
    '▀',
    '▄',
    // Box drawing, from the bulletin board's frames and rules.
    '╔',
    '╗',
    '╚',
    '╝',
    '╠',
    '╣',
    '╟',
    '╢',
    '═',
    '║',
    '─',
    '│',
    // Markers, from the Markdown renderer. The task-list box is deliberately
    // absent: no font in this family has a geometric shape for it, so the
    // renderer draws one when it sees it.
    '•',
    // Stand-ins for the two emoji the contact page uses. A canvas has no access
    // to the browser's emoji font — the per-glyph fallback that makes them work
    // in the DOM does not exist once the glyphs come from one atlas — so the
    // terminal draws an icon instead. See `substituted`.
    SUBSTITUTE_FOR_TELEPHONE,
    SUBSTITUTE_FOR_BRIEFCASE,
];

/// Private-use codepoints for the icons the Nerd Font provides.
pub const SUBSTITUTE_FOR_TELEPHONE: char = '\u{f095}';
pub const SUBSTITUTE_FOR_BRIEFCASE: char = '\u{f0b1}';

/// Content characters the terminal shows as a different glyph.
///
/// The contact page uses a telephone and a briefcase. In the DOM they are emoji
/// and the browser substitutes a system emoji font per glyph, which is why they
/// work there. A glyph atlas has no such fallback, so without this they would
/// render as the missing-glyph box. An icon is a better answer than a box, and
/// it is the same answer a Nerd Font exists to give.
///
/// This is a rendering substitution, not a content change: the pages still
/// contain the emoji, so the static site still shows emoji.
pub fn substituted() -> Vec<(char, char)> {
    vec![
        ('\u{1f4de}', SUBSTITUTE_FOR_TELEPHONE),
        ('\u{1f4bc}', SUBSTITUTE_FOR_BRIEFCASE),
    ]
}

/// Every printable character the terminal should have a *real* glyph for: ASCII,
/// then everything the entity decoder can emit, then the built-in art.
///
/// The font build checks every character in here actually has a glyph in the
/// shipped font, so this list and the font cannot disagree. Anything not in here
/// is drawn as the renderer's own box, which is visible by construction.
///
/// Returned sorted and deduplicated so the atlas layout is stable.
pub fn terminal_charset() -> Vec<char> {
    let mut set: Vec<char> = (0x20u32..0x7F).map(|c| c as u8 as char).collect();

    // The decoder's table is the authority here. Anything it can produce has to
    // be displayable, or a page containing it loses characters.
    for (_, ch) in NAMED.iter() {
        set.push(*ch);
    }
    set.extend_from_slice(ART);

    set.sort_unstable();
    set.dedup();
    set
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text;

    #[test]
    fn the_ascii_range_is_present() {
        let set = terminal_charset();
        assert!(set.contains(&' '));
        assert!(set.contains(&'~'));
        assert!(
            set.iter().filter(|c| c.is_ascii()).count() == 95,
            "ASCII should be 95"
        );
    }

    #[test]
    fn every_character_the_decoder_can_emit_is_displayable() {
        // The test that matters. A new entity in `text.rs` that is not in the
        // charset fails here rather than rendering as a placeholder on a page.
        let set = terminal_charset();
        for (name, ch) in text::NAMED.iter() {
            assert!(
                set.contains(ch),
                "decoder can emit &{}; ({:?}) but the charset has no glyph for it",
                name,
                ch
            );
        }
    }

    #[test]
    fn the_characters_the_site_content_uses_are_displayable() {
        // Snapshotted from the built pages, not derived: an em dash in the
        // story, and a telephone and a briefcase on the contact page. The em
        // dash is also in the decoder's table, so the coverage test above would
        // catch it being dropped; the two emoji are not, which is why they are
        // named here.
        let set = terminal_charset();
        assert!(set.contains(&'\u{2014}'), "the em dash is in the content");

        for (content, substitute) in substituted() {
            assert!(
                set.contains(&substitute),
                "U+{:04X} stands in for U+{:04X} but has no glyph of its own",
                substitute as u32,
                content as u32
            );
        }
    }

    #[test]
    fn the_stand_ins_are_not_themselves_substituted() {
        // A substitution pointing at another substitution would chain, and the
        // renderer only resolves one step.
        let set = terminal_charset();
        for (_, substitute) in substituted() {
            assert!(
                !set.contains(&substitute) || substituted().iter().all(|(c, _)| *c != substitute),
                "U+{:04X} is a stand-in and also something else to stand in for",
                substitute as u32
            );
        }
    }

    #[test]
    fn the_bulletin_board_frames_are_displayable() {
        let set = terminal_charset();
        for ch in ['╔', '╗', '╚', '╝', '╠', '╣', '╟', '╢', '═', '║', '─', '│']
        {
            assert!(
                set.contains(&ch),
                "the BBS draws {:?} but the charset lacks it",
                ch
            );
        }
    }

    #[test]
    fn the_charset_is_sorted_and_deduplicated() {
        // The atlas layout is derived from this, so a stable order keeps the
        // glyph indices from moving between builds.
        let set = terminal_charset();
        let mut sorted = set.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(set, sorted);
    }

    #[test]
    fn decoding_then_displaying_never_loses_a_character() {
        // The end-to-end property: take a string with an entity in it, decode
        // it the way the shell does, and confirm every resulting character has
        // a glyph.
        let set = terminal_charset();
        for sample in [
            "We&rsquo;re",
            "a &mdash; b",
            "&ldquo;x&rdquo;",
            "wait&hellip;",
            "90&deg;",
        ] {
            for ch in text::decode_entities(sample).chars() {
                assert!(
                    set.contains(&ch),
                    "decoding {} produced {:?}, which has no glyph",
                    sample,
                    ch
                );
            }
        }
    }
}
