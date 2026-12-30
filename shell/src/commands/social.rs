use crate::state::SystemState;

/// What `social` asks the front door to do. Opening a URL is something only a
/// browser can do, so the command says so rather than returning text that the
/// shell has to recognise.
#[derive(Debug, PartialEq)]
pub enum Outcome {
    Text(String),
    Open(String),
}

pub fn handle(state: &SystemState, args: Vec<&str>) -> Outcome {
    let mut out = String::from("Connected Social Networks:\n");
    if state.socials.is_empty() {
        out.push_str(" (none configured)\n");
    } else {
        for social in &state.socials {
            out.push_str(&format!("  {}: {}\n", social.name, social.url));
        }
    }

    let Some(network) = args.first() else {
        out.push_str("\nUsage: social [network] — opens that network in a new tab.\n");
        return Outcome::Text(out);
    };

    // The name is echoed as typed. Lowercasing it meant `social GitHub`
    // complained about "github", which is not what the visitor typed.
    match state
        .socials
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case(network))
    {
        Some(social) => Outcome::Open(social.url.clone()),
        None => {
            let names: Vec<&str> = state.socials.iter().map(|s| s.name.as_str()).collect();
            let known = if names.is_empty() {
                "none are configured".to_string()
            } else {
                names.join(", ")
            };
            Outcome::Text(format!(
                "social: {}: no such network (known: {})",
                network, known
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Social;

    fn state_with_github() -> SystemState {
        let mut state = SystemState::default();
        state.socials.push(Social {
            name: "GitHub".to_string(),
            url: "https://github.com/example".to_string(),
        });
        state
    }

    #[test]
    fn a_known_network_is_an_open_request_for_its_url() {
        assert_eq!(
            handle(&state_with_github(), vec!["GitHub"]),
            Outcome::Open("https://github.com/example".to_string())
        );
    }

    #[test]
    fn an_unknown_network_is_text_and_names_what_was_typed() {
        let out = handle(&state_with_github(), vec!["Mastodon"]);
        assert!(matches!(out, Outcome::Text(ref t) if t.contains("Mastodon: no such network")));
    }

    #[test]
    fn no_argument_lists_the_networks() {
        let out = handle(&state_with_github(), vec![]);
        assert!(
            matches!(out, Outcome::Text(ref t) if t.contains("GitHub: https://github.com/example"))
        );
    }
}
