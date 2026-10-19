//! `grep`, as a stage of a pipeline: `ls -l /posts | grep rust`.
//!
//! On its own it has nothing to read, so the shell says so. As a stage it keeps
//! the lines of the stage before that contain the pattern, with their line types,
//! so a filtered listing still draws the way it would have.

use crate::WasmLine;

/// The lines that contain `pattern`. The match is a plain substring, not a regular
/// expression: the terminal has no use for a second language.
pub fn filter(lines: &[WasmLine], pattern: &str) -> Vec<WasmLine> {
    lines
        .iter()
        .filter(|line| line.text.contains(pattern))
        .cloned()
        .collect()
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

    #[test]
    fn keeps_only_the_lines_that_contain_the_pattern() {
        let lines = vec![line("hello-world"), line("node-architecture"), line("test")];
        let kept = filter(&lines, "node");
        assert_eq!(kept, vec![line("node-architecture")]);
    }

    #[test]
    fn a_pattern_that_matches_nothing_keeps_nothing() {
        assert!(filter(&[line("bio")], "zzz").is_empty());
    }
}
