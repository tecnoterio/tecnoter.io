//! Splitting a command line into words.
//!
//! The kernel used `split_whitespace`, which meant `cat "my page"` and
//! `mail "Jane Doe"` silently did the wrong thing — the two words arrived as
//! separate arguments and the second looked like a path. The browser had a
//! quote-aware split in `commands.js` that this replaced, and it had never been
//! used by anything the shell dispatched.

/// Split a line into arguments, honouring single and double quotes and
/// backslash escapes. An unterminated quote runs to the end of the line rather
/// than failing, which is what a person typing at a prompt expects.
pub fn tokenize(input: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut started = false;
    let mut quote: Option<char> = None;
    let mut chars = input.chars().peekable();

    while let Some(ch) = chars.next() {
        match quote {
            Some(q) if ch == q => {
                quote = None;
            }
            Some(_) => current.push(ch),
            None => match ch {
                '\\' => {
                    // A backslash escapes the next character, including a
                    // quote, so a path can contain one.
                    if let Some(next) = chars.next() {
                        current.push(next);
                        started = true;
                    }
                }
                '\'' | '"' => {
                    quote = Some(ch);
                    // An empty quoted string is still an argument.
                    started = true;
                }
                ch if ch.is_whitespace() => {
                    if started {
                        tokens.push(std::mem::take(&mut current));
                        started = false;
                    }
                }
                _ => {
                    current.push(ch);
                    started = true;
                }
            },
        }
    }

    if started {
        tokens.push(current);
    }
    tokens
}

/// Split a line at the pipes that are not inside quotes or escaped. Each part is
/// one stage of a pipeline; a line with no pipe is one stage.
pub fn split_pipeline(input: &str) -> Vec<&str> {
    let mut stages = Vec::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;
    let mut start = 0;
    for (index, ch) in input.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match quote {
            Some(open) if ch == open => quote = None,
            Some(_) => {}
            None => match ch {
                '\\' => escaped = true,
                '\'' | '"' => quote = Some(ch),
                '|' => {
                    stages.push(&input[start..index]);
                    start = index + ch.len_utf8();
                }
                _ => {}
            },
        }
    }
    stages.push(&input[start..]);
    stages
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pipe_splits_the_line_into_stages() {
        assert_eq!(split_pipeline("ls | grep bio"), vec!["ls ", " grep bio"]);
        assert_eq!(split_pipeline("ls"), vec!["ls"]);
    }

    #[test]
    fn a_pipe_inside_quotes_or_escaped_is_not_a_pipe() {
        assert_eq!(split_pipeline("grep 'a|b' x"), vec!["grep 'a|b' x"]);
        assert_eq!(split_pipeline("echo a\\|b"), vec!["echo a\\|b"]);
    }

    #[test]
    fn a_plain_line_splits_on_whitespace() {
        assert_eq!(tokenize("cat bio"), vec!["cat", "bio"]);
        assert_eq!(tokenize("  ls   -l  "), vec!["ls", "-l"]);
    }

    #[test]
    fn a_quoted_argument_stays_one_word() {
        assert_eq!(tokenize("cat \"my page\""), vec!["cat", "my page"]);
        assert_eq!(tokenize("mail 'Jane Doe'"), vec!["mail", "Jane Doe"]);
    }

    #[test]
    fn quotes_inside_quotes_are_literal() {
        assert_eq!(tokenize(r#"echo "it's fine""#), vec!["echo", "it's fine"]);
    }

    #[test]
    fn an_empty_quoted_string_is_still_an_argument() {
        assert_eq!(tokenize(r#"fortune ""#), vec!["fortune", ""]);
    }

    #[test]
    fn a_backslash_escapes_the_next_character() {
        assert_eq!(tokenize(r#"cat we\ ird"#), vec!["cat", "we ird"]);
        assert_eq!(tokenize(r#"cat \"quoted\""#), vec!["cat", "\"quoted\""]);
    }

    #[test]
    fn an_unterminated_quote_runs_to_the_end_of_the_line() {
        // Better than dropping the argument and reporting a missing file.
        assert_eq!(tokenize("cat \"unfinished"), vec!["cat", "unfinished"]);
    }

    #[test]
    fn an_empty_line_is_no_arguments() {
        assert!(tokenize("").is_empty());
        assert!(tokenize("    ").is_empty());
    }
}
