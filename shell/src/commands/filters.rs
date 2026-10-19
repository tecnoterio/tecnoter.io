//! The filters: commands that only make sense as a stage of a pipeline, reading
//! the lines before them. `ls -l /posts | grep rust | head 3`.
//!
//! On their own they have nothing to read, so the shell says so. As a stage they
//! keep the lines they are given with their line types, so a filtered listing
//! still draws the way it would have.

use crate::WasmLine;

/// How many lines `head` and `tail` keep when no count is given.
pub const DEFAULT_COUNT: usize = 10;

/// The lines that contain `pattern`. A plain substring, not a regular expression:
/// the terminal has no use for a second language.
pub fn grep(lines: &[WasmLine], pattern: &str) -> Vec<WasmLine> {
    lines
        .iter()
        .filter(|line| line.text.contains(pattern))
        .cloned()
        .collect()
}

/// The first `count` lines.
pub fn head(lines: &[WasmLine], count: usize) -> Vec<WasmLine> {
    lines.iter().take(count).cloned().collect()
}

/// The last `count` lines.
pub fn tail(lines: &[WasmLine], count: usize) -> Vec<WasmLine> {
    let start = lines.len().saturating_sub(count);
    lines[start..].to_vec()
}

/// The number of lines, as one line of text.
pub fn wc(lines: &[WasmLine]) -> Vec<WasmLine> {
    vec![WasmLine {
        text: lines.len().to_string(),
        line_type: "regular".to_string(),
    }]
}

/// The lines in alphabetical order. Text lines only: a line that is a table row or
/// a rule is still a line, and sorts with the rest.
pub fn sort(lines: &[WasmLine]) -> Vec<WasmLine> {
    let mut sorted = lines.to_vec();
    sorted.sort_by(|a, b| a.text.cmp(&b.text));
    sorted
}

/// The lines with each run of equal neighbours reduced to one, as `uniq` does.
pub fn uniq(lines: &[WasmLine]) -> Vec<WasmLine> {
    let mut kept: Vec<WasmLine> = Vec::new();
    for line in lines {
        if kept.last().map(|k| k.text.as_str()) != Some(line.text.as_str()) {
            kept.push(line.clone());
        }
    }
    kept
}

/// A count given as an operand, or the default when there is none.
pub fn count_operand(arg: Option<&&str>) -> Result<usize, String> {
    match arg {
        None => Ok(DEFAULT_COUNT),
        Some(text) => text
            .parse::<usize>()
            .map_err(|_| format!("'{}' is not a number of lines", text)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str) -> WasmLine {
        WasmLine {
            text: text.to_string(),
            line_type: "regular".to_string(),
        }
    }

    fn texts(lines: &[WasmLine]) -> Vec<&str> {
        lines.iter().map(|l| l.text.as_str()).collect()
    }

    #[test]
    fn grep_keeps_only_the_lines_that_contain_the_pattern() {
        let lines = vec![line("hello-world"), line("node-architecture"), line("test")];
        assert_eq!(texts(&grep(&lines, "node")), vec!["node-architecture"]);
    }

    #[test]
    fn head_and_tail_take_from_each_end() {
        let lines = vec![line("a"), line("b"), line("c")];
        assert_eq!(texts(&head(&lines, 2)), vec!["a", "b"]);
        assert_eq!(texts(&tail(&lines, 2)), vec!["b", "c"]);
        assert_eq!(texts(&tail(&lines, 9)), vec!["a", "b", "c"]);
    }

    #[test]
    fn wc_counts_the_lines_it_is_given() {
        assert_eq!(texts(&wc(&[line("a"), line("b")])), vec!["2"]);
    }

    #[test]
    fn sort_and_uniq_order_then_collapse_repeats() {
        let lines = vec![line("b"), line("a"), line("b")];
        assert_eq!(texts(&sort(&lines)), vec!["a", "b", "b"]);
        assert_eq!(texts(&uniq(&sort(&lines))), vec!["a", "b"]);
    }

    #[test]
    fn a_count_that_is_not_a_number_is_refused() {
        assert_eq!(count_operand(Some(&"3")), Ok(3));
        assert!(count_operand(Some(&"many")).is_err());
        assert_eq!(count_operand(None), Ok(DEFAULT_COUNT));
    }
}
