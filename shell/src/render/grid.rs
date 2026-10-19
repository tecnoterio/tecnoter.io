//! The screen buffer.
//!
//! This is the part of a terminal that owns a cell grid: what is in each cell,
//! where the cursor is, what scrolls, and how the same text is expressed both
//! for drawing and for reading. Keeping it here rather than in the display is
//! the whole point — wrapping, scrolling and selection all need to agree with
//! each other, and three implementations of "where does this line break" is how
//! the terminal ended up with a display that disagreed with itself.
//!
//! It knows nothing about canvases, WebGL or the DOM. It is handed characters
//! and produces a grid.

/// What a single cell holds.
///
/// A `char` rather than a byte, because the content is not ASCII: the bulletin
/// board's logo is box-drawing characters and a visitor's note may be anything.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Cell {
    pub ch: char,
    /// Packed 0x00RRGGBB. Zero is a colour rather than a sentinel, so a cell is
    /// never "unset".
    pub fg: u32,
    pub bg: u32,
    /// Bold, underline, and so on. A bitfield because there are two of them and
    /// a struct per cell would triple the buffer.
    pub attr: u8,
}

pub const BOLD: u8 = 1;
pub const UNDERLINE: u8 = 2;

impl Default for Cell {
    fn default() -> Self {
        Cell {
            ch: ' ',
            fg: 0x00FFB000,
            bg: 0x00000000,
            attr: 0,
        }
    }
}

impl Cell {
    pub fn is_blank(&self) -> bool {
        self.ch == ' ' && self.attr == 0
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cursor {
    pub col: usize,
    pub row: usize,
}

/// One row of the grid.
///
/// The cells are the only state. An earlier version also cached each row's text
/// alongside them and had to be told to keep the two in step; the cache
/// desynchronised the first time a test wrote a character, which is a better
/// argument against it than any reasoning about how often it would have been
/// read. Text is derived, so it cannot be stale.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub cells: Vec<Cell>,
}

impl Row {
    /// The row as text, with trailing blanks removed. This is what the mirror
    /// selects on and what `plain_text` is built from.
    pub fn text(&self) -> String {
        self.cells
            .iter()
            .map(|c| c.ch)
            .collect::<String>()
            .trim_end()
            .to_string()
    }
}

/// A character the atlas does not have.
pub const FALLBACK: char = '\u{fffd}';

#[derive(Clone, Debug)]
pub struct Screen {
    pub cols: usize,
    pub rows: usize,
    pub cursor: Cursor,
    /// The visible screen, `rows` tall. Output scrolls out of the bottom of it.
    buffer: Vec<Row>,
    /// Everything that has scrolled off the top, oldest first.
    ///
    /// A terminal is not only a screen, it is a screen plus the history behind
    /// it. The DOM display is a scrolling document, so every line ever printed
    /// is still there to scroll back to; a cell grid that keeps only `rows` lines
    /// throws that away, which for a terminal whose job is reading posts is the
    /// difference between a reader and a display.
    history: Vec<Row>,
    /// True once the buffer has scrolled past its top, so the mirror knows
    /// whether the top row is real output.
    pub scrolled: bool,
}

/// How much history to keep. A line is a `char` per column plus its text, so
/// this is the real memory cost: at 200 columns a hundred thousand lines is
/// tens of megabytes, and a visitor scrolling a site is not reading that far.
pub const MAX_HISTORY: usize = 5_000;

impl Screen {
    pub fn new(cols: usize, rows: usize) -> Self {
        let cols = cols.max(1);
        let rows = rows.max(1);
        Self {
            cols,
            rows,
            cursor: Cursor { col: 0, row: 0 },
            buffer: (0..rows)
                .map(|_| Row {
                    cells: vec![Cell::default(); cols],
                })
                .collect(),
            history: Vec::new(),
            scrolled: false,
        }
    }

    /// Change the shape, keeping as much text as still fits.
    ///
    /// This is what makes the terminal adaptive: the columns come from the
    /// viewport rather than being fixed at 80, so a narrow window reflows and a
    /// wide one uses the space. Reflowing means re-wrapping, which is why the
    /// plain text of every row is kept — see `reflow`.
    pub fn resize(&mut self, cols: usize, rows: usize) {
        let cols = cols.max(1);
        let rows = rows.max(1);
        if cols == self.cols && rows == self.rows {
            return;
        }

        let text = self.plain_text();
        let cursor_line = self.cursor.row;
        self.cols = cols;
        self.rows = rows;
        self.buffer = (0..rows)
            .map(|_| Row {
                cells: vec![Cell::default(); cols],
            })
            .collect();
        self.cursor = Cursor { col: 0, row: 0 };
        self.scrolled = false;

        // Re-wrap from the top so a narrow terminal splits rows that no longer
        // fit.
        //
        // Widening does NOT rejoin them, and cannot: a wrapped line is just a
        // row of cells, and once the break is in the grid the information that
        // it was not a real newline is gone. No terminal rejoins on resize —
        // xterm and vim do not — and pretending otherwise here would mean
        // keeping a parallel record of which breaks were real, which is a second
        // source of truth with everything that goes wrong. New text wraps to the
        // new width; old rows keep the shape they were drawn at.
        if !text.is_empty() {
            self.reflow(&text);
        }

        // Put the cursor on the last row it was on, or the last row available.
        let target = cursor_line.min(self.rows.saturating_sub(1));
        self.cursor.row = target;
        self.cursor.col = self.buffer[target]
            .text()
            .chars()
            .count()
            .min(self.cols - 1);
    }

    /// Write text, wrapping and scrolling as needed. Whether the screen scrolled
    /// is on `self.scrolled`, rather than returned: an earlier version returned
    /// a count it never actually computed.
    pub fn write(&mut self, text: &str) {
        for ch in text.chars() {
            match ch {
                '\n' => {
                    self.newline();
                }
                '\r' => self.cursor.col = 0,
                // The display sends tabs as spaces rather than carrying a tab
                // stop through the grid, but accept them here.
                '\t' => {
                    let next = ((self.cursor.col / 8) + 1) * 8;
                    while self.cursor.col < next && self.cursor.col < self.cols {
                        self.put(' ');
                    }
                }
                c if (c as u32) < 0x20 && c != '\n' && c != '\r' && c != '\t' => {}
                c => {
                    if self.cursor.col >= self.cols {
                        self.newline();
                    }
                    self.put(c);
                }
            }
        }
    }

    fn put(&mut self, ch: char) {
        let col = self.cursor.col;
        let row = self.cursor.row;
        self.buffer[row].cells[col] = Cell {
            ch,
            ..Cell::default()
        };
        self.cursor.col += 1;
    }

    fn newline(&mut self) {
        self.cursor.col = 0;
        if self.cursor.row + 1 < self.rows {
            self.cursor.row += 1;
        } else {
            // The row leaving the top is history, not rubbish.
            let departed = self.buffer.remove(0);
            self.history.push(departed);
            if self.history.len() > MAX_HISTORY {
                self.history.remove(0);
            }
            self.buffer.push(Row {
                cells: vec![Cell::default(); self.cols],
            });
            self.scrolled = true;
        }
    }

    /// Re-wrap `text` into the current width, filling rows from the top.
    fn reflow(&mut self, text: &str) {
        for row in self.buffer.iter_mut() {
            row.cells = vec![Cell::default(); self.cols];
        }
        for line in text.split('\n') {
            self.write(line);
            self.newline();
        }
        // A reflow leaves the cursor past the last line; put it back on it.
        if self.cursor.row > 0 {
            self.cursor.row -= 1;
        }
        let row = self.cursor.row;
        self.cursor.col = self.buffer[row].text().chars().count().min(self.cols - 1);
    }

    /// Every row's text, newline separated, trailing blank rows dropped.
    pub fn plain_text(&self) -> String {
        let mut rows: Vec<String> = self.buffer.iter().map(|r| r.text()).collect();
        while rows.last().map_or(false, |last| last.is_empty()) {
            rows.pop();
        }
        rows.join("\n")
    }

    pub fn row(&self, index: usize) -> Option<&Row> {
        self.buffer.get(index)
    }

    /// How many lines have scrolled off the top.
    pub fn history_len(&self) -> usize {
        self.history.len()
    }

    /// The whole transcript: everything scrolled off the top, then the screen.
    ///
    /// This is what a reader scrolls back through, and what the text layer
    /// carries so the page still has real text to select and find.
    pub fn transcript(&self) -> Vec<String> {
        let mut out: Vec<String> = self
            .history
            .iter()
            .chain(self.buffer.iter())
            .map(|row| row.text())
            .collect();
        while out.last().map_or(false, |last| last.is_empty()) {
            out.pop();
        }
        out
    }

    /// What a reader sees: one screen's worth of the transcript, ending
    /// `offset` lines before the live bottom.
    ///
    /// This is deliberately not the whole transcript. The transcript is what
    /// the text layer carries so the page can be searched and selected; this is
    /// what the canvas draws, and a canvas draws a screen.
    ///
    /// Scrolling back is clamped at both ends: it stops at the first line rather
    /// than showing nothing, and it stops at the live view rather than running
    /// off the end.
    pub fn viewport(&self, offset: usize) -> Vec<String> {
        let all = self.transcript();
        if all.is_empty() {
            return Vec::new();
        }
        let end = all
            .len()
            .saturating_sub(offset)
            .max(self.rows.min(all.len()));
        let start = end.saturating_sub(self.rows);
        all[start..end].to_vec()
    }

    /// The furthest back a reader can scroll, in lines.
    pub fn max_scrollback(&self) -> usize {
        self.history.len()
    }

    /// Forget the history. The screen keeps running; a reader asking not to be
    /// remembered is not a thing a terminal usually offers, but `clear` is.
    pub fn clear_history(&mut self) {
        self.history.clear();
    }

    pub fn rows(&self) -> &[Row] {
        &self.buffer
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(cols: usize, rows: usize) -> Screen {
        Screen::new(cols, rows)
    }

    #[test]
    fn a_new_screen_is_blank() {
        let s = screen(80, 24);
        assert_eq!(s.plain_text(), "");
        assert!(s
            .rows()
            .iter()
            .all(|r| r.cells.iter().all(|c| c.is_blank())));
    }

    #[test]
    fn text_lands_in_cells() {
        let mut s = screen(80, 24);
        s.write("hi");
        assert_eq!(s.plain_text(), "hi");
        assert_eq!(s.row(0).unwrap().cells[0].ch, 'h');
        assert_eq!(s.row(0).unwrap().cells[1].ch, 'i');
        assert_eq!(s.cursor.col, 2);
    }

    #[test]
    fn a_newline_moves_down_and_back() {
        let mut s = screen(80, 24);
        s.write("one\ntwo");
        assert_eq!(s.plain_text(), "one\ntwo");
        assert_eq!(s.cursor.row, 1);
    }

    #[test]
    fn a_carriage_return_does_not_move_down() {
        let mut s = screen(80, 24);
        s.write("one\rtwo");
        assert_eq!(s.plain_text(), "two");
    }

    #[test]
    fn text_wraps_at_the_width() {
        let mut s = screen(5, 3);
        s.write("abcdefgh");
        assert_eq!(s.plain_text(), "abcde\nfgh");
    }

    #[test]
    fn a_character_exactly_on_the_boundary_starts_the_next_row() {
        let mut s = screen(3, 3);
        s.write("abc");
        assert_eq!(s.plain_text(), "abc");
        s.write("d");
        assert_eq!(s.plain_text(), "abc\nd");
    }

    #[test]
    fn the_screen_scrolls_when_the_cursor_is_on_the_last_row() {
        // Two rows hold "one" and "two"; the third line forces the scroll.
        let mut s = screen(10, 2);
        s.write("one\ntwo\nthree");
        assert_eq!(s.plain_text(), "two\nthree");
        assert!(s.scrolled);
    }

    #[test]
    fn scrolling_discards_the_oldest_row() {
        let mut s = screen(10, 2);
        s.write("one\ntwo\nthree");
        assert_eq!(s.plain_text(), "two\nthree");
    }

    #[test]
    fn trailing_blanks_are_not_part_of_the_text() {
        let mut s = screen(40, 5);
        s.write("x");
        assert_eq!(s.row(0).unwrap().text(), "x");
        assert_eq!(s.row(0).unwrap().cells.len(), 40);
    }

    #[test]
    fn control_characters_are_dropped() {
        let mut s = screen(40, 5);
        s.write("a\u{7}b\u{1b}c");
        assert_eq!(s.plain_text(), "abc");
    }

    #[test]
    fn tabs_advance_to_the_next_eight_column_stop() {
        let mut s = screen(40, 5);
        s.write("ab\tc");
        assert_eq!(s.row(0).unwrap().text(), "ab      c");
    }

    // --- adaptive sizing ---

    #[test]
    fn narrowing_rewraps_the_text() {
        let mut s = screen(20, 10);
        s.write("the quick brown fox");
        assert_eq!(s.plain_text(), "the quick brown fox");

        s.resize(10, 10);
        assert_eq!(s.plain_text(), "the quick\nbrown fox");
    }

    #[test]
    fn widening_does_not_rejoin_a_wrapped_line() {
        // A cell grid cannot tell a wrap from a newline once written, so this is
        // the same as any other terminal: widening the window does not undo the
        // break, and text written afterwards uses the new width.
        let mut s = screen(10, 10);
        s.write("the quick brown fox");
        s.resize(20, 10);
        assert_eq!(s.plain_text(), "the quick\nbrown fox");

        s.write("\nnew text");
        assert_eq!(s.plain_text(), "the quick\nbrown fox\nnew text");
    }

    #[test]
    fn resizing_never_loses_text() {
        // Whatever the shape, every character typed has to still be there.
        // Whitespace is excluded from the comparison because a hard wrap in the
        // middle of a word leaves no character behind, and this grid breaks long
        // words rather than letting them overflow.
        let letters = |t: &str| -> String { t.chars().filter(|c| !c.is_whitespace()).collect() };

        let mut s = screen(20, 10);
        s.write("the quick brown fox jumps over the lazy dog");
        let original = letters(&s.plain_text());

        for cols in [8usize, 13, 40, 100] {
            s.resize(cols, 10);
            assert_eq!(
                letters(&s.plain_text()),
                original,
                "lost text at cols={}",
                cols
            );
        }
    }

    #[test]
    fn resizing_keeps_the_cursor_on_its_row() {
        let mut s = screen(20, 10);
        s.write("one\ntwo\nthree");
        assert_eq!(s.cursor.row, 2);
        s.resize(20, 5);
        assert!(s.cursor.row < 5);
    }

    #[test]
    fn resizing_to_the_same_size_changes_nothing() {
        let mut s = screen(20, 10);
        s.write("hello");
        let before = s.plain_text();
        s.resize(20, 10);
        assert_eq!(s.plain_text(), before);
        assert_eq!(s.cursor.col, 5);
    }

    #[test]
    fn a_zero_sized_request_is_clamped_rather_than_panicking() {
        // A container can report zero during a layout pass; a terminal that
        // divided by it would be a crash on a resize.
        let mut s = screen(80, 24);
        s.resize(0, 0);
        assert_eq!(s.cols, 1);
        assert_eq!(s.rows, 1);
        s.write("still alive");
        assert!(s.cols >= 1);
    }

    #[test]
    fn the_grid_is_always_full_width() {
        // Every row must have exactly `cols` cells, or the renderer would index
        // past the end of a short row.
        for cols in [1usize, 7, 80, 200] {
            let mut s = screen(cols, 3);
            s.write("some text that may or may not wrap around the edge");
            for row in s.rows() {
                assert_eq!(row.cells.len(), cols, "cols={}", cols);
            }
        }
    }

    #[test]
    fn multibyte_text_survives_the_round_trip() {
        let mut s = screen(40, 5);
        s.write("░▒▓█ 日本語");
        assert_eq!(s.plain_text(), "░▒▓█ 日本語");
        assert_eq!(s.row(0).unwrap().cells[0].ch, '░');
    }

    #[test]
    fn plain_text_drops_trailing_blank_rows_only() {
        let mut s = screen(10, 5);
        s.write("one\n\ntwo");
        assert_eq!(s.plain_text(), "one\n\ntwo");
    }

    // --- history ---

    #[test]
    fn a_line_that_scrolls_off_is_kept_as_history() {
        // This is the whole point: a terminal whose job is reading posts has to
        // remember what it printed. The DOM display is a scrolling document, so
        // every line is still there; a grid that keeps only `rows` lines is a
        // display, not a terminal.
        let mut s = screen(20, 3);
        s.write("one");
        s.write("\n");
        s.write("two");
        s.write("\n");
        s.write("three");
        s.write("\n");
        s.write("four");

        assert_eq!(s.plain_text(), "two\nthree\nfour", "the screen");
        assert_eq!(s.history_len(), 1);
        assert_eq!(s.transcript(), vec!["one", "two", "three", "four"]);
    }

    #[test]
    fn the_screen_is_the_tail_of_the_transcript() {
        let mut s = screen(20, 2);
        s.write("a\nb\nc\nd");
        let transcript = s.transcript();
        assert_eq!(
            &transcript[transcript.len() - 2..],
            &["c".to_string(), "d".to_string()]
        );
    }

    #[test]
    fn a_reader_looks_back_through_a_window() {
        let mut s = screen(20, 2);
        s.write("a\nb\nc\nd\ne");
        assert_eq!(s.max_scrollback(), 3);

        // The live view is the bottom of the transcript.
        assert_eq!(s.viewport(0), vec!["d", "e"]);

        // Scrolling back moves the window up, a screen at a time or a line at a
        // time, and the text a reader selects is the same text either way.
        assert_eq!(s.viewport(1), vec!["c", "d"]);
        assert_eq!(s.viewport(2), vec!["b", "c"]);
        assert_eq!(s.viewport(3), vec!["a", "b"]);
    }

    #[test]
    fn the_view_is_always_one_screen() {
        // The canvas draws a screen, so the view is bounded by the screen
        // height however far back it is scrolled.
        let mut s = screen(20, 4);
        s.write("a\nb\nc\nd\ne\nf\ng");
        for back in 0..=s.max_scrollback() {
            assert!(
                s.viewport(back).len() <= 4,
                "back {} showed {} lines",
                back,
                s.viewport(back).len()
            );
        }
    }

    #[test]
    fn scrolling_back_past_the_start_never_shows_nothing() {
        let mut s = screen(20, 2);
        s.write("a\nb\nc\nd");
        // It stops at the first line rather than leaving a blank screen.
        assert_eq!(s.viewport(10_000), vec!["a", "b"]);
        assert!(!s.viewport(10_000).is_empty());
    }

    #[test]
    fn the_transcript_holds_what_the_view_cannot() {
        // The view is a screen; the transcript is everything. Both are needed:
        // the canvas draws the first, the page searches and selects the second.
        let mut s = screen(20, 2);
        s.write("a\nb\nc\nd");
        assert_eq!(s.transcript(), vec!["a", "b", "c", "d"]);
        assert_eq!(s.viewport(0), vec!["c", "d"]);
        assert_eq!(s.viewport(2), vec!["a", "b"]);
    }

    #[test]
    fn history_is_capped_so_a_long_session_cannot_grow_without_end() {
        // A line is a char per column, so unbounded history on a 200-column
        // terminal is tens of megabytes for a visitor who scrolled for fun.
        let mut s = screen(20, 1);
        for i in 0..(MAX_HISTORY + 50) {
            s.write(&format!("line {}", i));
            s.write("\n");
        }
        assert!(
            s.history_len() <= MAX_HISTORY,
            "{} lines kept",
            s.history_len()
        );
        // And what is kept is the most recent, not the oldest.
        assert!(s
            .transcript()
            .last()
            .unwrap()
            .contains(&format!("line {}", MAX_HISTORY + 49)));
    }

    #[test]
    fn clearing_the_history_leaves_the_screen_alone() {
        let mut s = screen(20, 2);
        s.write("a\nb\nc");
        assert_eq!(s.history_len(), 1);
        s.clear_history();
        assert_eq!(s.history_len(), 0);
        assert_eq!(s.plain_text(), "b\nc", "the screen keeps running");
    }

    #[test]
    fn a_transcript_with_nothing_in_it_is_empty() {
        let s = screen(20, 5);
        assert!(s.transcript().is_empty());
        assert_eq!(s.max_scrollback(), 0);
    }
}
