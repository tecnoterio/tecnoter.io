use crate::state::SystemState;

pub fn handle(state: &SystemState, args: Vec<&str>) -> String {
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
        return out;
    };

    // The name is echoed as typed. Lowercasing it meant `social GitHub`
    // complained about "github", which is not what the visitor typed.
    match state
        .socials
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case(network))
    {
        Some(social) => format!("_OPEN_URL_{}", social.url),
        None => {
            let names: Vec<&str> = state.socials.iter().map(|s| s.name.as_str()).collect();
            let known = if names.is_empty() {
                "none are configured".to_string()
            } else {
                names.join(", ")
            };
            format!("social: {}: no such network (known: {})", network, known)
        }
    }
}
