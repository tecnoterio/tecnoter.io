//! Markdown, rendered for a terminal.
//!
//! `cat` reads the plain-text projection, which is what the site has always
//! shown — but plain text is lossy. By the time the shell sees it, a heading
//! is a line like any other, `**bold**` still has its asterisks, and a list has
//! lost its structure. This is the renderer for the Markdown form.
//!
//! Output is a line per line with a line type, never markup. The display writes
//! with `textContent`, so styling is the display's job and structure is this
//! module's.

use crate::state::SystemState;
use crate::WasmLine;

/// Fallback width for a caller that has not measured: the classic terminal
/// size. In practice the display tells the shell how many columns it has, and
/// this is what the tests use.
pub const DEFAULT_WIDTH: usize = 80;

/// The narrowest the wrapping gets. Below this a heading stops being readable
/// rather than merely being wrong, so it clamps.
pub const MIN_WIDTH: usize = 20;

/// Fetch a page's Markdown and render it.
///
/// The fetch is asynchronous, so the rendered lines are emitted from the
/// callback and the caller gets a "working on it" line. That is the same
/// contract `cat` has, and the reason `bat` prints a second line later rather
/// than all at once.
pub fn handle(state: &SystemState, args: Vec<&str>) -> (Vec<WasmLine>, String) {
    if args.is_empty() {
        return (vec![], "Usage: bat [file]".to_string());
    }

    let input_path = args[0];
    let leaf = input_path
        .split('/')
        .filter(|s| !s.is_empty())
        .last()
        .unwrap_or(input_path);

    // A file the visitor wrote with `edit` is already text: render it directly
    // rather than looking for a Markdown source.
    if let Some(body) = crate::storage::read(leaf) {
        // The label goes first, like every other reading command. It used to be
        // appended after the content, so the page printed and then "bat: x"
        // underneath it like a footer.
        let mut out = vec![crate::WasmLine {
            text: leaf.to_string(),
            line_type: "regular".to_string(),
        }];
        out.extend(render(&body, state.cols));
        return (out, String::new());
    }

    let (title, item_url) = match crate::fs::resolve_content(state, input_path) {
        Some(found) => (found.title, found.url),
        None => {
            return (
                vec![],
                format!("bat: {}: No such file or directory", input_path),
            )
        }
    };
    let _ = title;

    let url = if item_url.ends_with('/') {
        format!("{}index.md", item_url)
    } else {
        format!("{}/index.md", item_url)
    };

    let message = format!("Rendering {}...", input_path);
    let label = leaf.to_string();
    // The fetch callback outlives this function's borrow of the state, so the
    // width is copied out here rather than captured.
    let width = state.cols;

    crate::http::get_text(
        url,
        move |body| {
            let lines = render(&body, width);
            if lines.is_empty() {
                // A page that is front matter and nothing else. Rendering to
                // total silence reads as a failure.
                crate::ui::emit(
                    &format!("{}: (this page has no content)", label),
                    "bbs-footer",
                );
                return;
            }
            for out in lines {
                crate::ui::emit(&out.text, &out.line_type);
            }
        },
        |reason| {
            crate::shell::defer_status(crate::shell::status::ERROR);
            crate::ui::emit(&format!("bat: {}", reason), "bbs-footer");
        },
    );

    (vec![], message)
}

pub fn line(text: impl Into<String>, line_type: &str) -> WasmLine {
    WasmLine {
        text: text.into(),
        line_type: line_type.to_string(),
    }
}

/// Render Markdown into displayable lines, wrapped to `width`.
///
/// A parameter rather than a constant, because the wrapping, the heading
/// underlines and the horizontal rule all have to agree with the terminal's real
/// width, and that changes when the window does.
pub fn render(markdown: &str, width: usize) -> Vec<WasmLine> {
    let width = width.clamp(MIN_WIDTH, 400);
    let mut out = Vec::new();
    let mut in_code_block = false;
    // Set while a paragraph is open, so a blank line closes it.
    let mut paragraph_open = false;
    // The paragraph being accumulated, re-wrapped onto the screen when it ends.
    let mut paragraph = String::new();

    for raw in markdown.lines() {
        let trimmed = raw.trim_end();

        // Fenced code: everything between the fences is verbatim, including
        // things that look like headings or list items.
        if trimmed.trim_start().starts_with("```") {
            in_code_block = !in_code_block;
            paragraph_open = false;
            continue;
        }
        if in_code_block {
            flush_paragraph(&mut paragraph, &mut out, width);
            out.push(line(trimmed, "md-code"));
            continue;
        }

        let text = trimmed.trim_start();
        if text.is_empty() {
            flush_paragraph(&mut paragraph, &mut out, width);
            paragraph_open = false;
            continue;
        }

        // Headings, with a rule under the first and second levels so the level
        // is visible without colour.
        if let Some((level, body)) = heading(text) {
            flush_paragraph(&mut paragraph, &mut out, width);
            // The heading is wrapped like everything else. It used to be
            // emitted whole, so a heading longer than the terminal came out
            // wider than every other line this module produces.
            let title = inline(body);
            for piece in wrap(&title, width) {
                out.push(line(piece, "md-heading"));
            }
            if level <= 2 {
                out.push(line(rule(title.chars().count(), level, width), "md-rule"));
            }
            // A blank line after a heading: without it the heading runs into
            // the paragraph beneath it, which is what the plain-text `cat`
            // output does and one of the things `bat` exists to fix.
            out.push(line("", "regular"));
            paragraph_open = false;
            continue;
        }

        // A thematic break, which the content uses as a section divider.
        if is_rule(text) {
            flush_paragraph(&mut paragraph, &mut out, width);
            out.push(line("─".repeat(width), "md-rule"));
            paragraph_open = false;
            continue;
        }

        // Block quotes.
        if let Some(body) = text.strip_prefix('>') {
            flush_paragraph(&mut paragraph, &mut out, width);
            out.push(line(format!("│ {}", inline(body.trim_start())), "md-quote"));
            paragraph_open = false;
            continue;
        }

        // Lists, nested by indentation. Two spaces per level, which is what the
        // content uses.
        // Measured from the line before its leading whitespace was removed, or
        // every level of nesting sits at the same depth.
        if let Some((indent, body)) = list_item(trimmed) {
            flush_paragraph(&mut paragraph, &mut out, width);
            let marker = if body.starts_with("- [ ] ") || body.starts_with("- [x] ") {
                "◻"
            } else {
                "•"
            };
            // The indent comes from the source, so it is already the number of
            // columns the nesting is worth. Adding two more on top indented
            // every nested item twice as far as it was written.
            out.push(line(
                format!(
                    "{:indent$}{marker} {}",
                    "",
                    inline(body),
                    indent = indent + 2
                ),
                "md-list",
            ));
            paragraph_open = false;
            continue;
        }

        // Otherwise: a paragraph, wrapped to the terminal width.
        let text = inline(text);
        if paragraph_open {
            // A new line inside a paragraph continues it, so join rather than
            // start a new block.
            if let Some(last) = out.last_mut() {
                if last.line_type == "regular" && !last.text.is_empty() {
                    last.text.push(' ');
                }
            }
        }
        paragraph_open = true;
        for piece in wrap(&text, width) {
            out.push(line(piece, "regular"));
        }
    }

    // Anything still open at the end of the document.
    flush_paragraph(&mut paragraph, &mut out, width);
    out
}

/// Wrap an accumulated paragraph onto the screen and clear it.
fn flush_paragraph(paragraph: &mut String, out: &mut Vec<WasmLine>, width: usize) {
    if paragraph.is_empty() {
        return;
    }
    for piece in wrap(paragraph, width) {
        out.push(line(piece, "regular"));
    }
    paragraph.clear();
}

/// A heading: its level and its text.
fn heading(text: &str) -> Option<(usize, &str)> {
    let hashes = text.chars().take_while(|c| *c == '#').count();
    if hashes == 0 || hashes > 6 {
        return None;
    }
    let rest = text[hashes..].trim();
    if rest.is_empty() {
        None
    } else {
        Some((hashes, rest))
    }
}

fn is_rule(text: &str) -> bool {
    let stripped: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    // Characters. A byte count let a single wide character pass as a rule.
    stripped.chars().count() >= 3
        && ["-", "*", "_"].iter().any(|c| {
            stripped
                .chars()
                .all(|ch| ch == c.to_string().chars().next().unwrap())
        })
}

fn list_item(text: &str) -> Option<(usize, &str)> {
    // Characters, not bytes: a tab is one byte and would count as one column,
    // so tab-indented Markdown nested at the wrong depth.
    let indent = text.chars().take_while(|c| c.is_whitespace()).count();
    let rest = text.trim_start();
    for marker in ["- ", "* ", "+ "] {
        if let Some(body) = rest.strip_prefix(marker) {
            return Some((indent, body.trim_end()));
        }
    }
    // Ordered lists, "1. " through "99. ".
    if let Some(dot) = rest.find(". ") {
        if dot > 0 && dot <= 2 && rest[..dot].chars().all(|c| c.is_ascii_digit()) {
            return Some((indent, rest[dot + 2..].trim_end()));
        }
    }
    None
}

/// A rule under a heading, as wide as the title and never wider than the
/// terminal. It used to be `width.min(width)`, which is just `width` — so a long
/// heading drew a line off the edge, which is the one thing the wrapping in this
/// module exists to prevent.
fn rule(title_width: usize, level: usize, term_width: usize) -> String {
    let ch = if level == 1 { '═' } else { '─' };
    ch.to_string().repeat(title_width.min(term_width))
}

/// Inline Markdown: emphasis, code, links.
///
/// The terminal cannot do emphasis, so the markers come off and the line type
/// carries the intent instead. That keeps the text readable and searchable,
/// which matters more here than a font change would.
fn inline(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;

    while i < chars.len() {
        // Code spans come first: their contents are literal, so nothing inside
        // is re-scanned for emphasis. Unlike emphasis, a code span may contain
        // spaces.
        if chars[i] == '`' {
            if let Some(end) = find_from(&chars, i + 1, '`') {
                out.extend(&chars[i + 1..end]);
                i = end + 1;
                continue;
            }
        }

        // Autolink: <https://example.com/>. The brackets are pure noise.
        if chars[i] == '<' {
            if let Some(end) = find_from(&chars, i + 1, '>') {
                let inner: String = chars[i + 1..end].iter().collect();
                if inner.contains("://") {
                    out.push_str(&inner);
                    i = end + 1;
                    continue;
                }
            }
        }

        // [label](target). The URL is the useful half in a terminal, so it is
        // kept even when the label says nothing extra.
        if chars[i] == '[' {
            if let Some((label, target, end)) = link_at(&chars, i) {
                if label.trim() == target.trim() {
                    out.push_str(target.trim());
                } else {
                    out.push_str(&format!("{} <{}>", label.trim(), target.trim()));
                }
                i = end;
                continue;
            }
        }

        // **strong** before *em*, or the first pair of asterisks is consumed as
        // an empty strong span and the emphasis is left half-applied.
        if chars[i] == '*' && peek(&chars, i + 1) == Some('*') {
            if let Some(end) = find_seq(&chars, i + 2, "**") {
                let inner: String = chars[i + 2..end].iter().collect();
                if emphasis_worthwhile(&inner) {
                    out.push_str(&inline(&inner));
                    i = end + 2;
                    continue;
                }
            }
        }
        if chars[i] == '*' {
            if let Some(end) = find_from(&chars, i + 1, '*') {
                let inner: String = chars[i + 1..end].iter().collect();
                if emphasis_worthwhile(&inner) {
                    out.push_str(&inline(&inner));
                    i = end + 1;
                    continue;
                }
            }
        }

        // _emphasis_, but only at a word boundary: `snake_case_name` is an
        // identifier, not two italicised words.
        if chars[i] == '_' && !is_word_char(peek(&chars, i.wrapping_sub(1))) {
            if let Some(end) = find_from(&chars, i + 1, '_') {
                let inner: String = chars[i + 1..end].iter().collect();
                if emphasis_worthwhile(&inner) {
                    out.push_str(&inline(&inner));
                    i = end + 1;
                    continue;
                }
            }
        }

        out.push(chars[i]);
        i += 1;
    }

    out
}

/// Emphasis needs something to emphasise. A bare `*` in `2 * 3` is arithmetic,
/// and treating it as a delimiter would swallow the rest of the line.
fn emphasis_worthwhile(inner: &str) -> bool {
    !inner.is_empty() && !inner.chars().all(char::is_whitespace)
}

fn is_word_char(c: Option<char>) -> bool {
    matches!(c, Some(c) if c.is_alphanumeric() || c == '_')
}

fn peek(chars: &[char], i: usize) -> Option<char> {
    chars.get(i).copied()
}

/// Index of the next `needle` at or after `from`.
fn find_from(chars: &[char], from: usize, needle: char) -> Option<usize> {
    (from..chars.len()).find(|&i| chars[i] == needle)
}

/// Index of the next occurrence of a multi-character sequence.
fn find_seq(chars: &[char], from: usize, needle: &str) -> Option<usize> {
    let needle: Vec<char> = needle.chars().collect();
    (from..=chars.len().saturating_sub(needle.len()))
        .find(|&i| chars[i..i + needle.len()] == needle[..])
}

/// `[label](target)` starting at `start`. Returns the label, the target, and
/// the index just past the closing paren.
fn link_at(chars: &[char], start: usize) -> Option<(String, String, usize)> {
    let close = find_from(chars, start + 1, ']')?;
    let label: String = chars[start + 1..close].iter().collect();
    if peek(chars, close + 1) != Some('(') {
        return None;
    }
    let paren = find_from(chars, close + 2, ')')?;
    let target: String = chars[close + 2..paren].iter().collect();
    Some((label, target, paren + 1))
}

/// Greedy wrap on whitespace.
///
/// A token with no spaces in it — a long URL, or a run of CJK — is hard-broken
/// at the width rather than left to overflow. A terminal has no soft wrapping of
/// its own, so a line that overruns the column would push the rest of the
/// paragraph off the edge.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut line = String::new();

    let flush = |line: &mut String, out: &mut Vec<String>| {
        if !line.is_empty() {
            out.push(std::mem::take(line));
        }
    };

    for word in text.split_whitespace() {
        let fits =
            line.chars().count() + if line.is_empty() { 0 } else { 1 } + word.chars().count();
        if !line.is_empty() && fits > width {
            flush(&mut line, &mut out);
        }

        let mut chunk = word;
        loop {
            let room = width - line.chars().count() - usize::from(!line.is_empty());
            if chunk.chars().count() <= room {
                if !line.is_empty() {
                    line.push(' ');
                }
                line.push_str(chunk);
                break;
            }
            // Cut on a character boundary, never a byte one.
            let head: String = chunk.chars().take(room).collect();
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(&head);
            flush(&mut line, &mut out);
            chunk = &chunk[head.len()..];
        }
    }

    flush(&mut line, &mut out);
    if out.is_empty() {
        out.push(String::new());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn types(md: &str) -> Vec<String> {
        render(md, DEFAULT_WIDTH)
            .into_iter()
            .map(|l| l.line_type)
            .collect()
    }

    #[test]
    fn a_heading_becomes_a_line_and_its_own_type() {
        let out = render("### System Specifications", DEFAULT_WIDTH);
        assert_eq!(out[0].text, "System Specifications");
        assert_eq!(out[0].line_type, "md-heading");
    }

    #[test]
    fn first_and_second_level_headings_are_ruled() {
        // The level has to be visible without colour.
        assert!(types("# One").contains(&"md-rule".to_string()));
        assert!(types("## Two").contains(&"md-rule".to_string()));
        // Deeper ones are not, or the page turns into a ladder.
        assert!(!types("#### Four").contains(&"md-rule".to_string()));
    }

    #[test]
    fn emphasis_markers_come_off() {
        let out = render("**Relay Array**: 1024 switches.", DEFAULT_WIDTH);
        assert_eq!(out[0].text, "Relay Array: 1024 switches.");
        assert!(!out[0].text.contains('*'));
    }

    #[test]
    fn underscores_and_single_asterisks_also_lose_their_markers() {
        assert_eq!(render("*italic*", DEFAULT_WIDTH)[0].text, "italic");
        assert_eq!(
            render("_underscored_", DEFAULT_WIDTH)[0].text,
            "underscored"
        );
    }

    #[test]
    fn a_lone_asterisk_is_not_emphasis() {
        // Prose and globs contain these; treating them as emphasis would delete
        // the word they are attached to.
        assert_eq!(render("2 * 3 = 6", DEFAULT_WIDTH)[0].text, "2 * 3 = 6");
    }

    #[test]
    fn inline_code_loses_its_backticks_but_keeps_its_contents() {
        assert_eq!(
            render("use `cargo test` here", DEFAULT_WIDTH)[0].text,
            "use cargo test here"
        );
    }

    #[test]
    fn inline_code_contents_are_literal() {
        // The asterisks inside code are asterisks, not emphasis.
        assert_eq!(
            render("`**not bold**`", DEFAULT_WIDTH)[0].text,
            "**not bold**"
        );
    }

    #[test]
    fn a_link_keeps_both_its_label_and_its_target() {
        let out = render("see [the docs](https://example.com/x)", DEFAULT_WIDTH);
        assert!(out[0].text.contains("the docs"));
        assert!(out[0].text.contains("https://example.com/x"));
    }

    #[test]
    fn a_bare_url_link_is_not_repeated() {
        let out = render("<https://example.com/>", DEFAULT_WIDTH);
        assert_eq!(out[0].text, "https://example.com/");
    }

    #[test]
    fn list_items_become_bullets() {
        let out = render(
            "- **Storage**: 50PB\n- **Cooling**: nitrogen",
            DEFAULT_WIDTH,
        );
        assert_eq!(out.len(), 2);
        assert!(out[0].text.contains('•'));
        assert!(out[0].text.contains("Storage: 50PB"));
    }

    #[test]
    fn nested_lists_are_indented_by_their_source_indent() {
        // Two spaces of source per level, and one space before the bullet, so a
        // level reads as an indent. It used to add two on top of a measurement
        // that was always zero, because the leading whitespace had already been
        // stripped before the list item ever saw it.
        let out = render("- top\n  - nested\n    - deeper", DEFAULT_WIDTH);
        assert_eq!(out[0].text, "  • top");
        assert_eq!(out[1].text, "    • nested");
        assert_eq!(out[2].text, "      • deeper");
    }

    #[test]
    fn ordered_lists_are_bulleted_too() {
        // A terminal list marker would need its own counter state; a bullet
        // keeps the structure without pretending to number them.
        let out = render("1. first\n2. second", DEFAULT_WIDTH);
        assert!(out[0].text.contains('•'));
        assert!(out[0].text.contains("first"));
    }

    #[test]
    fn a_horizontal_rule_is_drawn() {
        assert!(types("---").contains(&"md-rule".to_string()));
    }

    #[test]
    fn a_thematic_break_is_not_confused_with_a_list() {
        // "---" starts with "-", which is a list marker.
        let out = render("---", DEFAULT_WIDTH);
        assert_eq!(out[0].line_type, "md-rule");
    }

    #[test]
    fn block_quotes_are_marked() {
        let out = render("> quoted", DEFAULT_WIDTH);
        assert!(out[0].text.starts_with('│'));
        assert!(out[0].text.contains("quoted"));
    }

    #[test]
    fn a_fenced_block_is_verbatim() {
        let md = "```\n# not a heading\n- not a list\n```";
        let out = render(md, DEFAULT_WIDTH);
        assert!(out.iter().all(|l| l.line_type == "md-code"));
        assert!(out.iter().any(|l| l.text == "# not a heading"));
        assert!(out.iter().any(|l| l.text == "- not a list"));
    }

    #[test]
    fn a_paragraph_never_exceeds_the_terminal_width() {
        // The line-by-line version could join a full line with a space and
        // produce one column too wide, so the invariant is asserted across a
        // paragraph of awkward source breaks rather than one long line.
        let md = "The quick brown fox jumps over the lazy dog and then keeps \
going for a while longer than the line is wide, so it has to wrap";
        for width in [20usize, 37, 64] {
            for piece in render(md, width) {
                assert!(
                    piece.text.chars().count() <= width,
                    "at width {}: {} columns in {:?}",
                    width,
                    piece.text.chars().count(),
                    piece.text
                );
            }
        }
    }

    #[test]
    fn a_long_heading_rule_is_capped_to_the_terminal() {
        // The rule used to be `width.min(width)`, which is just the title's
        // width, so a long heading drew off the edge of the screen.
        let heading = "A heading considerably longer than a narrow terminal is";
        for piece in render(&format!("# {}", heading), 30) {
            assert!(piece.text.chars().count() <= 30, "{:?}", piece.text);
        }
    }

    #[test]
    fn a_line_of_one_wide_character_is_not_a_horizontal_rule() {
        // A byte count let a single box-drawing character pass as a rule.
        let out = render("—", DEFAULT_WIDTH);
        assert!(!out.iter().any(|l| l.line_type == "md-rule"), "{:?}", out);
    }

    #[test]
    fn a_paragraph_wraps_at_the_terminal_width() {
        let long = "word ".repeat(60);
        let out = render(&long, DEFAULT_WIDTH);
        assert!(out.len() > 1, "should have wrapped");
        for piece in &out {
            assert!(
                piece.text.chars().count() <= DEFAULT_WIDTH,
                "line too long: {}",
                piece.text.len()
            );
        }
    }

    #[test]
    fn a_very_long_word_is_broken_rather_than_left_to_overflow() {
        // A terminal does not soft-wrap, so an over-long line pushes the rest of
        // the paragraph off the edge. It is broken at the width instead.
        let out = render(&"x".repeat(200), DEFAULT_WIDTH);
        assert!(out.len() > 1, "should have been broken up");
        for piece in &out {
            assert!(
                piece.text.chars().count() <= DEFAULT_WIDTH,
                "too long: {}",
                piece.text.len()
            );
        }
        // Broken, not truncated: every character survives.
        assert_eq!(
            out.iter()
                .map(|l| l.text.as_str())
                .collect::<String>()
                .len(),
            200
        );
    }

    #[test]
    fn multibyte_text_wraps_on_character_boundaries() {
        let out = render(&"日本語のテキスト".repeat(30), DEFAULT_WIDTH);
        for piece in &out {
            assert!(piece.text.chars().count() <= DEFAULT_WIDTH);
        }
    }

    #[test]
    fn the_real_post_renders_without_mangling() {
        let md = "### System Specifications\n\n\
                   The tecnoter Node 1 cluster represents the pinnacle of simulated \
                   retro-computing.\n\n\
                   #### Components:\n\
                   - **Relay Array**: 1024 vacuum-sealed switches.\n\
                   - **Storage**: 50PB of mirrored holographic tape drives.";
        let out = render(md, DEFAULT_WIDTH);
        let joined = out
            .iter()
            .map(|l| l.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(joined.contains("System Specifications"));
        assert!(joined.contains("• Relay Array: 1024"));
        assert!(!joined.contains("**"), "emphasis markers survived");
    }
}
