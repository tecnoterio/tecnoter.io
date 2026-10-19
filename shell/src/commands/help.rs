use crate::registry;

/// The help text is generated from the command table, so it cannot advertise a
/// command the shell does not have — which is how `stats` ended up listed here
/// and routed nowhere.
pub fn handle() -> String {
    let mut out = vec![format!(
        "{} commands. Type 'help' for this list, 'man [command]' for detail.",
        registry::COMMANDS.len()
    )];

    let width = registry::COMMANDS
        .iter()
        .map(|c| c.usage.len())
        .max()
        .unwrap_or(8)
        .max(6);

    for command in registry::COMMANDS {
        // Aliases belong next to the command, once, not as extra rows.
        let aliases = command.aliases;
        let desc = if aliases.is_empty() {
            command.desc.to_string()
        } else {
            format!("{} (also: {})", command.desc, aliases.join(", "))
        };
        out.push(format!(
            "  {:<width$}  {}",
            command.usage,
            desc,
            width = width
        ));
    }

    out.join("\n")
}
