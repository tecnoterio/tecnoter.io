//! The internal instructions a front door sends to the kernel.
//!
//! The browser drives the kernel with lines that begin with an underscore:
//! `_boot`, `_login guest`, `_history_prev`, and so on. They are not commands,
//! and the registry does not list them, so a visitor cannot type one by
//! accident. They used to be matched as strings deep in `dispatch`. They are
//! parsed once, here, into this enum, and everything after `parse` is typed.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Instruction {
    Boot,
    StartLogin,
    /// The username, lowercased. Empty when none was given.
    Login(String),
    /// The slug of the post to read, empty when none was given.
    ReadInternal(String),
    /// The command line to remember, with its arguments rejoined.
    HistoryPush(String),
    HistoryPrev,
    HistoryNext,
    MatrixTick,
}

impl Instruction {
    /// The instruction a line names, or `None` if the line is not one.
    pub fn parse(parts: &[&str]) -> Option<Instruction> {
        let name = parts.first()?.to_lowercase();
        let rest = &parts[1..];
        Some(match name.as_str() {
            "_boot" => Instruction::Boot,
            "_start_login" => Instruction::StartLogin,
            "_login" => {
                Instruction::Login(rest.first().map(|s| s.to_lowercase()).unwrap_or_default())
            }
            "_read_internal" => Instruction::ReadInternal(rest.first().unwrap_or(&"").to_string()),
            "_history_push" => Instruction::HistoryPush(rest.join(" ")),
            "_history_prev" => Instruction::HistoryPrev,
            "_history_next" => Instruction::HistoryNext,
            "_matrix_tick" => Instruction::MatrixTick,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_instruction_the_browser_sends_parses() {
        assert_eq!(Instruction::parse(&["_boot"]), Some(Instruction::Boot));
        assert_eq!(
            Instruction::parse(&["_login", "BBS"]),
            Some(Instruction::Login("bbs".to_string()))
        );
        assert_eq!(
            Instruction::parse(&["_login"]),
            Some(Instruction::Login(String::new()))
        );
        assert_eq!(
            Instruction::parse(&["_history_push", "cat", "bio"]),
            Some(Instruction::HistoryPush("cat bio".to_string()))
        );
        assert_eq!(
            Instruction::parse(&["_matrix_tick"]),
            Some(Instruction::MatrixTick)
        );
    }

    #[test]
    fn a_visitor_command_is_not_an_instruction() {
        assert_eq!(Instruction::parse(&["ls", "/"]), None);
        assert_eq!(Instruction::parse(&["_unknown"]), None);
        assert_eq!(Instruction::parse(&[]), None);
    }
}
