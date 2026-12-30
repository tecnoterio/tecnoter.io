//! A small line-oriented editor.
//!
//! Not a full-screen one. That is not a shortcut — a full-screen editor needs a
//! screen buffer and cursor addressing, which is the renderer work in
//! `docs/terminal-rendering-spike.md`. The input here is an `<input>` element
//! and the prompt is a line, so the editor is a line editor: `edit`, type, `.`.
//!
//! The buffer lives in `SystemState` for the same reason history does. The
//! kernel is stateless — it takes state in and returns it out — so anything that
//! has to survive to the next line has to travel in that state.
//!
//! Bodies are not in state: it is serialized on every keystroke. Only the buffer
//! being edited is, and only while an edit is in progress.

use crate::storage;
use serde::{Deserialize, Serialize};

/// What one line of an edit session means.
#[derive(PartialEq, Eq, Debug)]
pub enum Line {
    /// Ordinary text, appended to the buffer.
    Text(String),
    /// A command such as `:w`, `:d 3`, `:q`.
    Command(String),
    /// A bare `.`, the classic end-of-input marker.
    Finish,
}

/// Lives in `SystemState` so it survives to the next line: the kernel takes
/// state in and returns it out, and an edit session spans many calls.
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct Editor {
    /// The file being edited, or empty for a scratch buffer.
    pub name: String,
    pub lines: Vec<String>,
    /// Unsaved changes.
    pub dirty: bool,
}

impl Editor {
    pub fn new(name: &str, body: &str) -> Self {
        // A trailing newline should not become a phantom empty last line.
        let lines: Vec<String> = if body.is_empty() {
            Vec::new()
        } else {
            body.trim_end_matches('\n')
                .split('\n')
                .map(str::to_string)
                .collect()
        };
        Self {
            name: name.to_string(),
            lines,
            dirty: false,
        }
    }

    pub fn body(&self) -> String {
        if self.lines.is_empty() {
            String::new()
        } else {
            format!("{}\n", self.lines.join("\n"))
        }
    }

    /// Classify an input line. Text that happens to start with a colon is
    /// escaped by starting it with a backslash.
    pub fn classify(line: &str) -> Line {
        if line == "." {
            return Line::Finish;
        }
        if let Some(rest) = line.strip_prefix('\\') {
            return Line::Text(rest.to_string());
        }
        if let Some(command) = line.strip_prefix(':') {
            return Line::Command(command.to_string());
        }
        Line::Text(line.to_string())
    }

    /// Apply a command. Returns what to print.
    pub fn command(&mut self, input: &str) -> String {
        let mut parts = input.split_whitespace();
        let name = parts.next().unwrap_or("");
        let rest: Vec<&str> = parts.collect();

        match name {
            "w" | "write" => self.write(rest.first().copied()),
            "q" | "quit" => "Closing.".to_string(),
            "p" | "print" => self.print(),
            "d" | "delete" => self.delete(rest.first().copied()),
            "l" | "list" => self.print(),
            "n" | "number" => format!("{} line(s).", self.lines.len()),
            "h" | "help" => help(),
            other => {
                if other.is_empty() {
                    help()
                } else {
                    format!("Unknown editor command ':{}'. Type ':h' for help.", other)
                }
            }
        }
    }

    fn write(&mut self, as_name: Option<&str>) -> String {
        // ":w other.txt" renames on save, which is the only way to name a
        // scratch buffer.
        if let Some(new_name) = as_name {
            if let Err(reason) = storage::validate(new_name) {
                return format!(":w {}", reason);
            }
            self.name = new_name.to_string();
        }
        if self.name.is_empty() {
            return "This buffer has no filename. Save it with ':w <name>'.".to_string();
        }
        match storage::write(&self.name, &self.body()) {
            Ok(()) => {
                self.dirty = false;
                format!("Wrote {} ({} line(s)).", self.name, self.lines.len())
            }
            Err(reason) => format!("Could not write {}: {}", self.name, reason),
        }
    }

    fn delete(&mut self, target: Option<&str>) -> String {
        let index = match target.and_then(|t| t.parse::<usize>().ok()) {
            Some(n) if n >= 1 && n <= self.lines.len() => n - 1,
            Some(n) => return format!("No line {} (buffer has {}).", n, self.lines.len()),
            None => {
                return match self.lines.pop() {
                    Some(line) => {
                        self.dirty = true;
                        format!("Deleted last line: {}", line)
                    }
                    None => "The buffer is already empty.".to_string(),
                }
            }
        };
        let line = self.lines.remove(index);
        self.dirty = true;
        format!("Deleted line {}: {}", index + 1, line)
    }

    fn print(&self) -> String {
        if self.lines.is_empty() {
            return "(the buffer is empty)".to_string();
        }
        self.lines
            .iter()
            .enumerate()
            .map(|(i, line)| format!("{:>4}  {}", i + 1, line))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

pub fn help() -> String {
    [
        "Editor commands:",
        "  :p          print the buffer with line numbers",
        "  :d [n]      delete line n, or the last line if omitted",
        "  :w [name]   write to storage, optionally under a new name",
        "  :q          close without saving",
        "  :h          this help",
        "  .           on a line of its own, finish editing",
        "",
        "Text starting with ':' is a command. To store a line that begins with",
        "one, start it with a backslash instead.",
    ]
    .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bare_dot_finishes() {
        assert_eq!(Editor::classify("."), Line::Finish);
        assert_eq!(Editor::classify(".."), Line::Text("..".to_string()));
        assert_eq!(Editor::classify(" ."), Line::Text(" .".to_string()));
    }

    #[test]
    fn a_colon_line_is_a_command() {
        assert_eq!(Editor::classify(":w"), Line::Command("w".to_string()));
        assert_eq!(Editor::classify(":d 3"), Line::Command("d 3".to_string()));
    }

    #[test]
    fn a_backslash_stores_a_line_that_starts_with_a_colon() {
        assert_eq!(Editor::classify("\\:w"), Line::Text(":w".to_string()));
    }

    #[test]
    fn ordinary_text_is_text() {
        assert_eq!(Editor::classify("hello"), Line::Text("hello".to_string()));
    }

    #[test]
    fn opening_an_existing_file_does_not_add_a_phantom_line() {
        let editor = Editor::new("notes", "one\ntwo\n");
        assert_eq!(editor.lines, vec!["one", "two"]);
    }

    #[test]
    fn opening_an_empty_file_gives_an_empty_buffer() {
        let editor = Editor::new("notes", "");
        assert!(editor.lines.is_empty());
    }

    #[test]
    fn the_body_round_trips() {
        let mut editor = Editor::new("notes", "");
        editor.lines = vec!["one".to_string(), "two".to_string()];
        assert_eq!(editor.body(), "one\ntwo\n");
    }

    #[test]
    fn an_empty_buffer_writes_as_empty_not_as_a_newline() {
        let editor = Editor::new("notes", "");
        assert_eq!(editor.body(), "");
    }

    #[test]
    fn deleting_without_a_number_removes_the_last_line() {
        let mut editor = Editor::new("notes", "one\ntwo\n");
        assert!(editor.command("d").contains("two"));
        assert_eq!(editor.lines, vec!["one"]);
    }

    #[test]
    fn deleting_a_numbered_line() {
        let mut editor = Editor::new("notes", "one\ntwo\nthree\n");
        assert!(editor.command("d 2").contains("two"));
        assert_eq!(editor.lines, vec!["one", "three"]);
    }

    #[test]
    fn deleting_a_line_that_is_not_there_says_so() {
        let mut editor = Editor::new("notes", "one\n");
        assert!(editor.command("d 9").contains("No line 9"));
        assert_eq!(editor.lines, vec!["one"]);
    }

    #[test]
    fn line_zero_is_not_a_line() {
        let mut editor = Editor::new("notes", "one\n");
        assert!(editor.command("d 0").contains("No line 0"));
    }

    #[test]
    fn deleting_from_an_empty_buffer_says_so() {
        let mut editor = Editor::new("notes", "");
        assert!(editor.command("d").contains("already empty"));
    }

    #[test]
    fn printing_an_empty_buffer_says_so() {
        let mut editor = Editor::new("notes", "");
        assert!(editor.command("p").contains("empty"));
    }

    #[test]
    fn printing_numbers_the_lines() {
        let mut editor = Editor::new("notes", "one\ntwo\n");
        let out = editor.command("p");
        assert!(out.contains("   1  one"), "{}", out);
        assert!(out.contains("   2  two"), "{}", out);
    }

    #[test]
    fn an_unknown_command_explains_itself() {
        let mut editor = Editor::new("notes", "");
        assert!(editor.command("zzz").contains("Unknown editor command"));
    }

    #[test]
    fn a_scratch_buffer_refuses_to_be_written_without_a_name() {
        let mut editor = Editor::default();
        editor.lines = vec!["x".to_string()];
        assert!(editor.command("w").contains("no filename"));
    }

    #[test]
    fn writing_under_a_new_name_renames_the_buffer() {
        // The only way to name a scratch buffer, so it has to work.
        let mut editor = Editor::default();
        editor.lines = vec!["x".to_string()];
        editor.command("w other.txt");
        assert_eq!(editor.name, "other.txt");
    }

    #[test]
    fn writing_under_an_unsafe_name_is_refused_and_does_not_rename() {
        let mut editor = Editor::new("notes", "x\n");
        let out = editor.command("w ../../etc/passwd");
        assert!(out.contains("path separator"), "{}", out);
        assert_eq!(editor.name, "notes");
    }

    #[test]
    fn filenames_that_escape_are_refused_by_storage_validation() {
        // The editor does its own check, but the invariant lives in storage so
        // every writer gets it.
        assert!(storage::validate("../../etc/passwd").is_err());
    }
}
