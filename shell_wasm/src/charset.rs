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
    '░', '▒', '▓', '█', '▀', '▄',
    // Box drawing, from the bulletin board's frames and rules.
    '╔', '╗', '╚', '╝', '╠', '╣', '╟', '╢', '═', '║', '─', '│',
    // Markers, from the Markdown renderer.
    '•', '◻',
    // The replacement drawn for a character the atlas has no entry for. It has
    // to be visible: a missing glyph drawn as a space makes text vanish, which
    // is the worst thing a terminal can do to a reader.
    '▯',
    // Used by the site's own content: a telephone and a briefcase on the
    // contact page. Both are outside the Basic Multilingual Plane, and both are
    // wider than one cell in most fonts, so they are clipped here where a real
    // terminal would give them two columns. That is a known limit, recorded in
    // the spike document, not something the charset can fix.
    '📞', '💼',
];

/// Every printable character the terminal should have a glyph for: ASCII, then
/// everything the entity decoder can emit, then the built-in art.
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
        assert!(set.iter().filter(|c| c.is_ascii()).count() == 95, "ASCII should be 95");
    }

    #[test]
    fn every_character_the_decoder_can_emit_is_displayable() {
        // The test that matters. A new entity in `text.rs` that is not in the
        // charset fails here rather than rendering as a placeholder on a page.
        let set = terminal_charset();
        for (name, ch) in text::NAMED.iter() {
            assert!(set.contains(ch), "decoder can emit &{}; ({:?}) but the charset has no glyph for it", name, ch);
        }
    }

    #[test]
    fn the_characters_the_site_content_uses_are_displayable() {
        // Snapshotted from the built pages, not derived: these are the only
        // non-ASCII characters the content actually contains — an em dash in
        // the story, and a telephone and a briefcase on the contact page. The
        // em dash is also in the decoder's table, so the coverage test above
        // would catch it being dropped; the two emoji would not, which is why
        // they are named here.
        let set = terminal_charset();
        for ch in ['\u{2014}', '\u{1F4DE}', '\u{1F4BC}'] {
            assert!(set.contains(&ch), "U+{:04X} is in the site content but not the charset", ch as u32);
        }
    }

    #[test]
    fn the_bulletin_board_frames_are_displayable() {
        let set = terminal_charset();
        for ch in ['╔', '╗', '╚', '╝', '╠', '╣', '╟', '╢', '═', '║', '─', '│'] {
            assert!(set.contains(&ch), "the BBS draws {:?} but the charset lacks it", ch);
        }
    }

    #[test]
    fn the_replacement_glyph_is_itself_displayable() {
        // A notdef that is not in the atlas would fall back to... the notdef.
        assert!(terminal_charset().contains(&'▯'));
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
        for sample in ["We&rsquo;re", "a &mdash; b", "&ldquo;x&rdquo;", "wait&hellip;", "90&deg;"] {
            for ch in text::decode_entities(sample).chars() {
                assert!(set.contains(&ch), "decoding {} produced {:?}, which has no glyph", sample, ch);
            }
        }
    }
}
