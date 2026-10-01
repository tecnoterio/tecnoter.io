//! The command table.
//!
//! This used to be written out four times — in `help`, in `man`, in the
//! completer, and implicitly in `shell.rs`'s dispatch — and they disagreed. The
//! clearest symptom: `help` advertised `stats`, which nothing routed, so typing
//! it produced "command not found". There is one list now and the other three
//! read it.

pub struct Command {
    pub name: &'static str,
    /// One line, for `help` and the not-found hint.
    pub desc: &'static str,
    /// Argument shape, for `help` and the not-found hint.
    pub usage: &'static str,
    /// The `man` synopsis block.
    pub synopsis: &'static str,
    /// The `man` description block.
    pub description: &'static str,
    /// Alternative spellings that dispatch to the same command.
    pub aliases: &'static [&'static str],
}

impl Command {
    /// Every name this command answers to, aliases included.
    pub fn names(&self) -> impl Iterator<Item = &'static str> {
        std::iter::once(self.name).chain(self.aliases.iter().copied())
    }
}

const fn cmd(
    name: &'static str,
    desc: &'static str,
    usage: &'static str,
    synopsis: &'static str,
    description: &'static str,
    aliases: &'static [&'static str],
) -> Command {
    Command { name, desc, usage, synopsis, description, aliases }
}

/// Every command the shell dispatches, in the order `help` shows them.
pub const COMMANDS: &[Command] = &[
    cmd("help", "Show available commands", "help",
        "help", "Displays a list of all commands recognized by the tecnoter.io shell.", &[]),
    cmd("man", "Show the manual for a command", "man [command]",
        "man [command]",
        "Displays the manual entry for a single command. With no argument it says so rather than dumping every page.", &[]),
    cmd("ls", "List directory contents", "ls [-l] [path]",
        "ls [-l] [path]",
        "Lists the entries in the current or specified directory. With -l, one entry per line with permissions, size and date.", &[]),
    cmd("cd", "Change directory", "cd [path]",
        "cd [path]",
        "Changes the working directory. With no argument, returns to the root.", &[]),
    cmd("cat", "Show file content", "cat [file]",
        "cat [file]",
        "Reads a post or page and prints it as plain text. Accepts a bare slug, or a full path.", &[]),
    cmd("bat", "Show a page with its Markdown formatting", "bat [file]",
        "bat [file]",
        "Like cat, but renders the page's Markdown: headings, lists, emphasis, code and quotes. `cat` flattens all of that away.", &[]),
    cmd("pwd", "Print the working directory", "pwd",
        "pwd", "Prints the current working directory.", &[]),
    cmd("mount", "Show where content and files come from", "mount",
        "mount",
        "Lists the sources the shell reads: the built site, its page bodies, and whatever the visitor has written themselves.", &[]),
    cmd("whoami", "Display system user info", "whoami",
        "whoami", "Displays the current user, host and session status.", &[]),
    cmd("bbs", "Launch the Bulletin Board System", "bbs [section]",
        "bbs [section]",
        "Enters the interactive node. With a section argument goes straight there: r for posts, c for categories, s for system stats, u for users.", &[]),
    cmd("stats", "Display system statistics", "stats",
        "stats",
        "Summarises node uptime, load, content counts and the current session.", &[]),
    cmd("uptime", "System availability timer", "uptime",
        "uptime", "Displays how long the node has been up.", &[]),
    cmd("fortune", "Random node wisdom", "fortune",
        "fortune", "Prints a random fortune from the node's collection.", &[]),
    cmd("cowsay", "Digital mascot ASCII art", "cowsay [text]",
        "cowsay [text]",
        "Draws the node mascot. With an argument, says it.", &[]),
    cmd("weather", "Simulated weather report", "weather",
        "weather", "Displays a simulated weather report for the node.", &["climate"]),
    cmd("top", "Display system processes", "top",
        "top", "Displays the processes currently running on the node.", &[]),
    cmd("who", "List online users", "who",
        "who", "Shows who is currently logged on to the node.", &[]),
    cmd("social", "Social media connections", "social [network]",
        "social [network]",
        "Lists the node's social links, or opens the named one in the browser.", &[]),
    cmd("curl", "Download content from a URL", "curl [url]",
        "curl [url]", "Fetches a URL and prints the response body, truncated if very long.", &[]),
    cmd("date", "Display system date", "date",
        "date", "Displays the current node date and time.", &[]),
    cmd("motd", "Show the message of the day", "motd",
        "motd", "Displays the node's welcome message.", &[]),
    cmd("matrix", "Experience the matrix", "matrix [mode]",
        "matrix [mode]",
        "Rains characters down the screen. Modes: binary (default), ascii, hex, tecnoter.", &[]),
    cmd("ansi", "Display random ANSI art", "ansi",
        "ansi", "Fetches a random piece of ANSI art and displays it.", &[]),
    cmd("ping", "Check that the kernel is responding", "ping",
        "ping", "Round-trips through the kernel and prints the reply.", &[]),
    cmd("mail", "Send mail to another user", "mail [username]",
        "mail [username]",
        "Addresses a message to a user. The following line is the body.", &[]),
    cmd("msg", "Send a message to the sysop", "msg",
        "msg",
        "Starts a message to the sysop. The body is the line typed next; this command takes no argument.",
        &["message"]),
    cmd("edit", "Edit a stored file", "edit [file]",
        "edit [file]",
        "Opens a line editor on a stored file, or a scratch buffer with no name. Subsequent lines are appended; a line containing only '.' finishes and saves. ':h' lists the editor commands.",
        &[]),
    cmd("rm", "Delete a stored file", "rm [file]",
        "rm [file]",
        "Deletes a file created by the editor.", &[]),
    cmd("clear", "Clear the screen", "clear",
        "clear", "Clears the display.", &[]),
    cmd("exit", "Terminate the session", "exit",
        "exit", "Ends the session.", &[]),
];

/// Look up a command by name or alias.
pub fn find(name: &str) -> Option<&'static Command> {
    let name = name.to_lowercase();
    COMMANDS.iter().find(|c| c.names().any(|n| n == name))
}

/// Every name and alias, for completion.
pub fn all_names() -> impl Iterator<Item = &'static str> {
    COMMANDS.iter().flat_map(|c| c.names())
}

/// The closest command to a misspelling, if one is close enough to be worth
/// suggesting. A shell that says "command not found" and stops is a shell that
/// makes the user remember the list; one that says "did you mean" does not.
pub fn closest(input: &str) -> Option<&'static Command> {
    let input = input.to_lowercase();
    // Every name is a prefix of the empty string, so without this an empty
    // input would confidently suggest `help`.
    if input.is_empty() {
        return None;
    }

    // A prefix is a stronger signal than a small edit distance: "co" almost
    // certainly means "cd" or "cat", not "top".
    let mut best: Option<(usize, &'static Command)> = None;
    for command in COMMANDS {
        for name in command.names() {
            let distance = edit_distance(&input, name);
            let close = name.starts_with(&input) || input.starts_with(name) || distance <= 2;
            if !close {
                continue;
            }
            // Prefer a prefix match, then the smallest edit distance.
            let score = if name.starts_with(&input) { 0 } else { distance + 1 };
            if best.map_or(true, |(best_score, _)| score < best_score) {
                best = Some((score, command));
            }
        }
    }
    best.map(|(_, command)| command)
}

/// Levenshtein distance, iterative over two rows. Commands are short, so the
/// cost of computing them all is not worth worrying about.
fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    if a.is_empty() {
        return b.len();
    }
    if b.is_empty() {
        return a.len();
    }

    let mut previous: Vec<usize> = (0..=b.len()).collect();
    let mut current = vec![0usize; b.len() + 1];

    for (i, ca) in a.iter().enumerate() {
        current[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cost = if ca == cb { 0 } else { 1 };
            current[j + 1] = (previous[j + 1] + 1)
                .min(current[j] + 1)
                .min(previous[j] + cost);
        }
        std::mem::swap(&mut previous, &mut current);
    }
    previous[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_is_unique() {
        let mut seen: Vec<&str> = all_names().collect();
        let count = seen.len();
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), count, "duplicate command name: {:?}", seen);
    }

    #[test]
    fn every_command_has_text() {
        for command in COMMANDS {
            assert!(!command.desc.is_empty(), "{} has no description", command.name);
            assert!(!command.synopsis.is_empty(), "{} has no synopsis", command.name);
            assert!(!command.description.is_empty(), "{} has no man text", command.name);
        }
    }

    #[test]
    fn find_works_for_names_and_aliases() {
        assert_eq!(find("ls").unwrap().name, "ls");
        assert_eq!(find("LS").unwrap().name, "ls");
        assert_eq!(find("msg").unwrap().name, "msg");
        assert_eq!(find("message").unwrap().name, "msg");
        assert_eq!(find("climate").unwrap().name, "weather");
        assert!(find("definitelynotacommand").is_none());
    }

    #[test]
    fn a_typo_gets_the_command_that_was_meant() {
        assert_eq!(closest("lss").unwrap().name, "ls");
        assert_eq!(closest("catt").unwrap().name, "cat");
        assert_eq!(closest("whioami").unwrap().name, "whoami");
        assert_eq!(closest("meassge").unwrap().name, "msg");
    }

    #[test]
    fn a_prefix_gets_the_command_that_was_meant() {
        assert_eq!(closest("whoam").unwrap().name, "whoami");
    }

    #[test]
    fn nonsense_gets_no_suggestion() {
        assert!(closest("zzzzzzzz").is_none());
        assert!(closest("").is_none());
    }

    #[test]
    fn edit_distance_basics() {
        assert_eq!(edit_distance("", "abc"), 3);
        assert_eq!(edit_distance("abc", ""), 3);
        assert_eq!(edit_distance("abc", "abc"), 0);
        assert_eq!(edit_distance("cat", "cats"), 1);
        assert_eq!(edit_distance("cat", "cut"), 1);
    }
}
