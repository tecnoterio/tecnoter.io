use crate::state::SystemState;

/// The one command every shell has, and the only way to read an exit status.
///
/// `$?` is the previous command's status. `$name` is the current user, `$cwd`
/// the working directory. Anything else is printed literally, so a lone `$` is
/// a dollar sign rather than a syntax error.
pub fn handle(state: &SystemState, args: Vec<&str>) -> String {
    let mut out = String::new();
    for (i, arg) in args.iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        out.push_str(&expand(state, arg));
    }
    out
}

fn expand(state: &SystemState, arg: &str) -> String {
    let mut out = String::with_capacity(arg.len());
    let chars: Vec<char> = arg.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        if chars[i] != '$' {
            out.push(chars[i]);
            i += 1;
            continue;
        }

        // "$?" is the previous status. A bare "$" is a dollar sign.
        if chars.get(i + 1) == Some(&'?') {
            out.push_str(&state.last_exit.to_string());
            i += 2;
            continue;
        }
        if chars.get(i + 1).is_none() || !chars[i + 1].is_ascii_alphabetic() {
            out.push('$');
            i += 1;
            continue;
        }

        let start = i + 1;
        let mut end = start;
        while end < chars.len() && chars[end].is_ascii_alphanumeric() {
            end += 1;
        }
        let name: String = chars[start..end].iter().collect();
        match name.as_str() {
            "user" => out.push_str(&state.current_user),
            "cwd" => out.push_str(&state.cwd),
            "host" => out.push_str("tecnoter.io"),
            // An unknown variable expands to nothing, as a shell does.
            _ => {}
        }
        i = end;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> SystemState {
        let mut state = SystemState::default();
        state.current_user = "guest".to_string();
        state.cwd = "/pages".to_string();
        state.last_exit = 127;
        state
    }

    #[test]
    fn plain_text_is_printed_as_is() {
        assert_eq!(handle(&state(), vec!["hello", "world"]), "hello world");
    }

    #[test]
    fn the_previous_status_is_readable() {
        assert_eq!(handle(&state(), vec!["$?"]), "127");
    }

    #[test]
    fn the_usual_variables_expand() {
        assert_eq!(
            handle(&state(), vec!["$user@$host:$cwd$"]),
            "guest@tecnoter.io:/pages$"
        );
    }

    #[test]
    fn a_bare_dollar_is_a_dollar_sign() {
        // Shell behaviour, and the alternative is a syntax error for prose
        // containing one.
        assert_eq!(handle(&state(), vec!["costs $5"]), "costs $5");
        assert_eq!(handle(&state(), vec!["$"]), "$");
    }

    #[test]
    fn an_unknown_variable_expands_to_nothing() {
        // Both are unknown, so both go: the "a" is the only thing left.
        assert_eq!(handle(&state(), vec!["a$nope$b"]), "a");
    }

    #[test]
    fn no_arguments_prints_an_empty_line() {
        assert_eq!(handle(&state(), vec![]), "");
    }
}
