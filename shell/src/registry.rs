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
    /// The options this command accepts, without the leading dash. Anything else
    /// starting with a dash is refused rather than ignored, which is what
    /// `ls -a` and `curl -s` used to do.
    pub flags: &'static [&'static str],
    /// How many operands it takes. Extra ones are refused rather than dropped:
    /// `ls /pages /posts` listing one of them in silence is worse than an error.
    pub max_operands: usize,
}

impl Command {
    /// Every name this command answers to, aliases included.
    pub fn names(&self) -> impl Iterator<Item = &'static str> {
        std::iter::once(self.name).chain(self.aliases.iter().copied())
    }
}

/// Declared once, so the help text, the manual, completion and the argument
/// check cannot disagree about what a command takes. `flags` is the options the
/// implementation actually honours — a test below walks this table and fails if
/// one claims something it does not.
// One row per command in the table below. A struct literal per row would
// double its length, so the constructor takes the fields positionally.
#[allow(clippy::too_many_arguments)]
const fn cmd(
    name: &'static str,
    desc: &'static str,
    usage: &'static str,
    synopsis: &'static str,
    description: &'static str,
    aliases: &'static [&'static str],
    flags: &'static [&'static str],
    max_operands: usize,
) -> Command {
    Command {
        name,
        desc,
        usage,
        synopsis,
        description,
        aliases,
        flags,
        max_operands,
    }
}

/// Every command the shell dispatches, in the order `help` shows them.
pub const COMMANDS: &[Command] = &[
    cmd("help", "Show available commands", "help [command]",
        "help [command]",
        "Lists every command. Given a command, shows its manual page — which is what most people type first, so refusing it sent them to the long way round.",
        &[], &[], 1),
    cmd("man", "Show the manual for a command", "man [command]",
        "man [command]",
        "Displays the manual entry for a single command. With no argument it says so rather than dumping every page.", &[], &[], 1),
    cmd("ls", "List directory contents", "ls [-l] [path]",
        "ls [-l] [path]",
        "Lists the entries in the current or specified directory. With -l, one entry per line with permissions, size and date.", &[], &["l"], 1),
    cmd("cd", "Change directory", "cd [path]",
        "cd [path]",
        "Changes the working directory. With no argument, returns to the root.", &[], &[], 1),
    cmd("cat", "Show file content", "cat [file...]",
        "cat [file...]",
        "Reads posts, pages and stored files and prints them one after another. A bare name is looked up anywhere; a path is read within the directory it names.",
        &[], &[], 32),
    cmd("bat", "Show a page with its Markdown formatting", "bat [file]",
        "bat [file]",
        "Like cat, but renders the page's Markdown: headings, lists, emphasis, code and quotes. `cat` flattens all of that away.", &[], &[], 1),
    cmd("echo", "Print its arguments", "echo [text]",
        "echo [text]",
        "Prints its arguments. $? is the previous command's status, and $user, $host and $cwd expand to the session.",
        &[], &[], 99),
    cmd("pwd", "Print the working directory", "pwd",
        "pwd", "Prints the current working directory.", &[], &[], 0),
    cmd("mount", "Show where content and files come from", "mount",
        "mount",
        "Lists the sources the shell reads: the built site, its page bodies, and whatever the visitor has written themselves.", &[], &[], 0),
    cmd("whoami", "Display system user info", "whoami",
        "whoami", "Displays the current user, host and session status.", &[], &[], 0),
    cmd("bbs", "Launch the Bulletin Board System", "bbs [section]",
        "bbs [section]",
        "Enters the interactive node. With a section argument goes straight there: r for posts, c for categories, s for system stats, u for users.", &[], &[], 1),
    cmd("stats", "Display system statistics", "stats",
        "stats",
        "Summarises node uptime, load, content counts and the current session.", &[], &[], 0),
    cmd("uptime", "System availability timer", "uptime",
        "uptime", "Displays how long the node has been up.", &[], &[], 0),
    cmd("fortune", "Random node wisdom", "fortune",
        "fortune", "Prints a random fortune from the node's collection.", &[], &[], 0),
    cmd("cowsay", "Digital mascot ASCII art", "cowsay [text]",
        "cowsay [text]",
        "Draws the node mascot. With an argument, says it.", &[], &[], 99),
    cmd("weather", "Simulated weather report", "weather",
        "weather", "Displays a simulated weather report for the node.",
        &["climate"], &[], 0),
    cmd("top", "Display system processes", "top",
        "top", "Displays the processes currently running on the node.",
        &[], &[], 0),
    cmd("who", "List online users", "who",
        "who", "Shows who is currently logged on to the node.", &[], &[], 0),
    cmd("grep", "Keep the lines that contain a pattern", "grep PATTERN",
        "grep PATTERN",
        "Only works after a pipe: ls -l /posts | grep rust. Lines are matched as plain text.", &[], &[], 1),
    cmd("head", "Keep the first lines", "head [N]", "head [N]",
        "Only works after a pipe: ls /posts | head 3. Keeps 10 lines unless told otherwise.", &[], &[], 1),
    cmd("tail", "Keep the last lines", "tail [N]", "tail [N]",
        "Only works after a pipe: ls /posts | tail 3. Keeps 10 lines unless told otherwise.", &[], &[], 1),
    cmd("wc", "Count the lines", "wc", "wc",
        "Only works after a pipe: ls /posts | wc. Prints how many lines it was given.", &[], &[], 0),
    cmd("sort", "Sort the lines", "sort", "sort",
        "Only works after a pipe: ls /pages | sort.", &[], &[], 0),
    cmd("uniq", "Drop repeated neighbouring lines", "uniq", "uniq",
        "Only works after a pipe, usually after sort: ls /pages | sort | uniq.", &[], &[], 0),
    cmd("social", "Social media connections", "social [network]",
        "social [network]",
        "Lists the node's social links, or opens the named one in the browser.", &[], &[], 1),
    // No options declared, because none are implemented. Declaring `-s`
    // because a real curl has it would make `curl -s url` pass the check and
    // then try to fetch a URL of "-s" — the exact silence this table exists to
    // remove. A test below fails if any command declares an option it does not
    // honour.
    cmd("curl", "Download content from a URL", "curl [url]",
        "curl [url]", "Fetches a URL and prints the response body, truncated if very long.",
        &[], &[], 1),
    cmd("date", "Display system date", "date",
        "date", "Displays the current node date and time.", &[], &[], 0),
    cmd("motd", "Show the message of the day", "motd",
        "motd", "Displays the node's welcome message.", &[], &[], 0),
    cmd("matrix", "Experience the matrix", "matrix [mode]",
        "matrix [mode]",
        "Rains characters down the screen. Modes: binary (default), ascii, hex, tecnoter.", &[], &[], 1),
    cmd("ansi", "Display ANSI art", "ansi [name]",
        "ansi [name]", "Shows a random piece of the site's ANSI art, or the one named. With no art in this build it says so.", &[], &[], 1),
    cmd("ping", "Check that the kernel is responding", "ping",
        "ping", "Round-trips through the kernel and prints the reply.", &[], &[], 0),
    cmd("mail", "Send mail to another user", "mail [username]",
        "mail [username]",
        "Opens a compose to a user; the following line is the body. Nothing is sent anywhere: this terminal has no network, and saying so is better than saying 'Mail sent.'", &[], &[], 1),
    cmd("msg", "Send a message to the sysop", "msg",
        "msg",
        "Opens a compose to the sysop; the following line is the body. Nothing is sent anywhere, for the same reason as mail.",
        &["message"], &[], 0),
    cmd("edit", "Edit a stored file", "edit [file]",
        "edit [file]",
        "Opens a line editor on a stored file, or a scratch buffer with no name. Subsequent lines are appended; a line containing only '.' finishes and saves. ':h' lists the editor commands.",
        &[], &[], 1),
    cmd("rm", "Delete stored files", "rm [-f] [file...]",
        "rm [-f] [file...]",
        "Deletes files created by the editor. Silent on success; with -f, a file that was not there is not an error.",
        &[], &["f"], 32),
    cmd("clear", "Clear the screen", "clear",
        "clear", "Clears the display.", &[], &[], 0),
    cmd("exit", "Terminate the session", "exit",
        "exit", "Ends the session.", &[], &[], 0),
];

/// Check a command line's arguments against what the command declared.
///
/// The reason this exists: an option the command did not know about used to be
/// ignored without a word, so `ls -a` looked exactly like `ls` and `curl -s`
/// tried to fetch a URL of "-s". And extra operands were dropped, so
/// `ls /pages /posts` listed one of them in silence — and `rm -rf notes.txt`
/// treated "-rf" as a filename and deleted nothing while appearing to work.
pub fn check_args(name: &str, args: &[&str]) -> Option<String> {
    let command = find(name)?;
    if name.starts_with('_') {
        return None;
    }

    for arg in args {
        // A lone "-" is a conventional "read from standard input", not an
        // option, and no command here reads one.
        if arg.len() < 2 || !arg.starts_with('-') {
            continue;
        }
        let option = arg.trim_start_matches('-');
        if !command.flags.contains(&option) {
            let spelled = if arg.starts_with("--") {
                format!("--{}", option)
            } else {
                format!("-{}", option)
            };
            return Some(match command.flags.first() {
                Some(known) => format!(
                    "{}: unrecognized option '{}' (try '{}')",
                    name,
                    spelled,
                    format_args!("-{}", known)
                ),
                None => format!(
                    "{}: unrecognized option '{}' (this command takes none)",
                    name, spelled
                ),
            });
        }
    }

    let operands = args.iter().filter(|a| !a.starts_with('-')).count();
    if operands > command.max_operands {
        return Some(format!("{}: too many arguments", name));
    }
    None
}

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
            let score = if name.starts_with(&input) {
                0
            } else {
                distance + 1
            };
            if best.is_none_or(|(best_score, _)| score < best_score) {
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
            assert!(
                !command.desc.is_empty(),
                "{} has no description",
                command.name
            );
            assert!(
                !command.synopsis.is_empty(),
                "{} has no synopsis",
                command.name
            );
            assert!(
                !command.description.is_empty(),
                "{} has no man text",
                command.name
            );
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
    fn an_unknown_option_is_refused() {
        // It used to be ignored, so `ls -a` looked exactly like `ls`.
        let problem = check_args("ls", &["-a"]).unwrap();
        assert!(problem.contains("unrecognized option '-a'"), "{}", problem);
        assert!(problem.contains("try '-l'"), "{}", problem);
    }

    #[test]
    fn an_option_a_command_does_not_have_is_refused_with_saying_so() {
        // `rm -rf notes.txt` used to treat "-rf" as a filename and delete
        // nothing, while appearing to work. `-r` is not implemented, so the
        // whole flag is refused rather than partly honoured.
        let problem = check_args("rm", &["-rf", "notes.txt"]).unwrap();
        assert!(problem.contains("unrecognized option '-rf'"), "{}", problem);
    }

    #[test]
    fn a_declared_option_is_accepted() {
        assert!(check_args("ls", &["-l", "/pages"]).is_none());
    }

    #[test]
    fn extra_operands_are_refused() {
        // `ls /pages /posts` used to list one of them in silence.
        assert!(check_args("ls", &["/pages", "/posts"]).is_some());
        assert!(check_args("ls", &["/pages"]).is_none());
    }

    #[test]
    fn a_lone_dash_is_not_an_option() {
        // Conventional for "read standard input", which nothing here does, so
        // it is treated as an operand rather than refused as a bad flag.
        assert!(check_args("ls", &["-"]).is_none());
    }

    #[test]
    fn a_command_with_no_options_says_so() {
        let problem = check_args("whoami", &["-x"]).unwrap();
        assert!(problem.contains("this command takes none"), "{}", problem);
    }

    #[test]
    fn an_alias_is_validated_under_its_own_name() {
        assert!(check_args("message", &["-x"]).is_some());
        assert!(check_args("climate", &["-x"]).is_some());
    }

    #[test]
    fn internal_commands_are_not_validated() {
        assert!(check_args("_history_push", &["-anything"]).is_none());
    }

    /// Every option the shell claims to implement. Adding a pair here is a
    /// promise that the command honours it, so the table cannot quietly grow
    /// options that do nothing — which is the failure this exists to prevent.
    const IMPLEMENTED: &[(&str, &str)] = &[("ls", "l"), ("rm", "f")];

    #[test]
    fn no_command_declares_an_option_it_does_not_honour() {
        for command in COMMANDS {
            for flag in command.flags {
                assert!(
                    IMPLEMENTED.contains(&(command.name, *flag)),
                    "{} declares -{} but nothing implements it",
                    command.name,
                    flag
                );
            }
        }
    }

    #[test]
    fn an_implemented_option_is_still_declared() {
        // The other direction: an implementation the table does not mention is
        // unreachable, because the check would refuse the key.
        for (name, flag) in IMPLEMENTED {
            let command = find(name).unwrap_or_else(|| panic!("{} is not a command", name));
            assert!(
                command.flags.contains(flag),
                "{} implements -{} but does not declare it",
                name,
                flag
            );
        }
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
