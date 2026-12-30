use crate::registry;

pub fn handle(args: Vec<&str>) -> String {
    let topic = match args.first() {
        Some(t) => *t,
        None => {
            return format!(
                "What manual page do you want? Try: {}",
                registry::COMMANDS
                    .iter()
                    .map(|c| c.name)
                    .take(6)
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        }
    };

    match registry::find(topic) {
        Some(command) => {
            // The same wording `help` uses, so the two do not describe an
            // alias differently.
            let names: Vec<&str> = command.names().collect();
            let header = if names.len() > 1 {
                format!("{} (also: {})", command.name, names[1..].join(", "))
            } else {
                command.name.to_string()
            };
            format!(
                "NAME\n    {header} - {desc}\n\nSYNOPSIS\n    {synopsis}\n\nDESCRIPTION\n    {description}",
                header = header,
                desc = command.desc,
                synopsis = command.synopsis,
                description = command.description
            )
        }
        None => {
            // Same hint as "command not found", because it is the same mistake.
            match registry::closest(topic) {
                Some(command) => format!(
                    "No manual entry for {topic}. Did you mean '{}'?",
                    command.name
                ),
                None => format!("No manual entry for {topic}. Try 'help' for the list."),
            }
        }
    }
}
