use crate::fs;
use crate::state::SystemState;
use serde::Serialize;

/// Commands offered at the prompt. Read from the command table so completion
/// cannot offer something the shell does not have, or miss something it does.
/// `help` order, on purpose: a Tab listing reads like the help text.
fn command_names() -> Vec<&'static str> {
    crate::registry::all_names().collect()
}

/// Commands that take a path, so their argument completes against the filesystem.
const PATH_COMMANDS: [&str; 3] = ["ls", "cat", "cd"];

/// What a Tab press should do. The display applies it; it does not decide it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Completion {
    /// "none", "insert", "prefix" or "list".
    pub action: &'static str,
    /// For "insert" and "prefix", the full replacement input line.
    pub value: String,
    /// For "list", the basenames to print.
    pub items: Vec<String>,
}

impl Completion {
    fn none() -> Self {
        Self { action: "none", value: String::new(), items: Vec::new() }
    }
}

/// A path argument broken into the pieces completion needs.
struct PathArg<'a> {
    command: &'a str,
    /// e.g. "/posts/" — empty when completing against the current directory.
    dir: &'a str,
    /// e.g. "he" — the partial entry name.
    tail: &'a str,
}

/// "ls /po" -> { command: "ls", dir: "/", tail: "po" }
/// "ls "    -> { command: "ls", dir: "",   tail: ""   }
fn split_path_arg(text: &str) -> Option<PathArg<'_>> {
    let (command, rest) = text.split_once(' ')?;
    match rest.rfind('/') {
        Some(idx) => Some(PathArg { command, dir: &rest[..idx + 1], tail: &rest[idx + 1..] }),
        None => Some(PathArg { command, dir: "", tail: rest }),
    }
}

/// The directory a path argument is being completed within.
fn search_dir(state: &SystemState, arg: &PathArg) -> String {
    if arg.dir.is_empty() {
        state.cwd.clone()
    } else {
        fs::resolve_path(&state.cwd, arg.dir.trim_end_matches('/'))
    }
}

/// Candidates for a path argument, as bare entry names. Neither the command
/// word nor the directory prefix is included: the shared-prefix arithmetic
/// would otherwise count them, and `complete` puts both back when it builds a
/// line.
fn path_matches(state: &SystemState, arg: &PathArg) -> Vec<String> {
    fs::get_directory_contents(state, &search_dir(state, arg))
        .unwrap_or_default()
        .into_iter()
        .filter(|entry| entry.starts_with(arg.tail))
        .collect()
}

fn is_directory(state: &SystemState, arg: &PathArg, entry: &str) -> bool {
    let resolved = fs::resolve_path(&search_dir(state, arg), entry);
    fs::is_dir(state, &resolved)
}

/// The single decision a set of candidates implies.
enum Choice {
    None,
    /// Exactly one candidate: use it.
    One(String),
    /// Several candidates sharing a prefix longer than what was typed.
    Prefix(String),
    /// Nothing more to add without listing.
    List(Vec<String>),
}

fn choose(matches: &[String], tab_count: i32, current_len: usize) -> Choice {
    match matches.len() {
        0 => Choice::None,
        1 => Choice::One(matches[0].clone()),
        _ => {
            let common = common_prefix(matches);
            if common.len() > current_len {
                Choice::Prefix(common)
            } else if tab_count >= 1 {
                // One press is enough to reach the listing. `tab_count` counts
                // every press on the key, including the ones that had nothing
                // to add, so a shared prefix is: first press adds the common
                // part, second press lists the candidates. It used to be two,
                // which was calibrated when only presses that did something
                // were counted — that made the list need a third press.
                Choice::List(matches.iter().map(|m| basename(m)).collect())
            } else {
                Choice::None
            }
        }
    }
}

/// The inline completion shown beside the cursor while typing: the remainder of
/// the single best match, or empty when the input is already as complete as it
/// gets.
pub fn suggest(state: &SystemState, input: &str) -> String {
    let text = input.trim_end();
    if text.is_empty() {
        return String::new();
    }

    // Completing a command word. With several candidates the common prefix is
    // shown rather than the first one: typing "m" with six commands in play is
    // not a request to be handed "mail".
    if !text.contains(' ') {
        let prefix = text.to_lowercase();
        let matches: Vec<String> = command_names()
            .into_iter()
            .filter(|c| c.starts_with(&prefix))
            .map(|c| c.to_string())
            .collect();
        let best = match matches.len() {
            1 => matches[0].clone(),
            n if n > 1 => common_prefix(&matches),
            _ => return String::new(),
        };
        return remainder(&best, &prefix);
    }

    // Completing a path argument, same rule: the common part rather than a
    // guess, because the suggestion is applied without confirmation.
    let arg = match split_path_arg(text) {
        Some(arg) if PATH_COMMANDS.contains(&arg.command) => arg,
        _ => return String::new(),
    };
    let mut matches = path_matches(state, &arg);
    matches.sort();
    let best = match matches.len() {
        1 => matches[0].clone(),
        n if n > 1 => common_prefix(&matches),
        _ => return String::new(),
    };
    remainder(&best, arg.tail)
}

/// What `typed` still needs to become `full`. Empty when `full` adds nothing,
/// which includes the case where the candidates share nothing past `typed`.
fn remainder(full: &str, typed: &str) -> String {
    if full.len() > typed.len() {
        full[typed.len()..].to_string()
    } else {
        String::new()
    }
}

/// Resolve a Tab press. `tab_count` is how many times Tab has already been hit
/// on this same input, which is what turns a shared prefix into a listing.
pub fn complete(state: &SystemState, input: &str, tab_count: i32) -> Completion {
    let text = input.trim_end();
    if text.is_empty() {
        return Completion::none();
    }

    if !text.contains(' ') {
        let prefix = text.to_lowercase();
        let matches: Vec<String> = command_names()
            .into_iter()
            .filter(|c| c.starts_with(&prefix))
            .map(|c| c.to_string())
            .collect();

        return match choose(&matches, tab_count, text.len()) {
            Choice::None => Completion::none(),
            // A command is never a directory, so it always takes a space.
            Choice::One(cmd) => Completion {
                action: "insert",
                value: format!("{} ", cmd),
                items: Vec::new(),
            },
            Choice::Prefix(common) => Completion {
                action: "prefix",
                value: common,
                items: Vec::new(),
            },
            Choice::List(items) => Completion { action: "list", value: String::new(), items },
        };
    }

    let arg = match split_path_arg(text) {
        Some(arg) if PATH_COMMANDS.contains(&arg.command) => arg,
        _ => return Completion::none(),
    };
    let mut matches = path_matches(state, &arg);
    matches.sort();

    match choose(&matches, tab_count, arg.tail.len()) {
        Choice::None => Completion::none(),
        Choice::One(entry) => {
            let trailing = if is_directory(state, &arg, &entry) { "/" } else { " " };
            Completion {
                action: "insert",
                value: format!("{} {}{}{}", arg.command, arg.dir, entry, trailing),
                items: Vec::new(),
            }
        }
        Choice::Prefix(common) => Completion {
            action: "prefix",
            value: format!("{} {}{}", arg.command, arg.dir, common),
            items: Vec::new(),
        },
        Choice::List(items) => Completion { action: "list", value: String::new(), items },
    }
}

fn basename(path: &str) -> String {
    path.rsplit('/').next().unwrap_or(path).to_string()
}

fn common_prefix(values: &[String]) -> String {
    let mut prefix = values[0].clone();
    for value in &values[1..] {
        while !value.starts_with(&prefix) {
            prefix.pop();
            if prefix.is_empty() {
                return String::new();
            }
        }
    }
    prefix
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Page, Post};

    fn state_with_one_post() -> SystemState {
        let mut state = SystemState::default();
        let mut post = Post::default();
        post.slug = "hello".to_string();
        state.posts.push(post);
        let mut page = Page::default();
        page.slug = "bio".to_string();
        state.pages.push(page);
        state
    }

    #[test]
    fn a_unique_command_completes_with_a_trailing_space() {
        let result = complete(&SystemState::default(), "whoa", 0);
        assert_eq!(result.action, "insert");
        assert_eq!(result.value, "whoami ");
    }

    #[test]
    fn commands_complete_in_help_order_not_alphabetically() {
        // The order comes from the command table, so this asserts against the
        // table rather than a list copied out of it — which is how the four
        // copies of the command list drifted apart in the first place.
        let result = complete(&SystemState::default(), "m", 2);
        assert_eq!(result.action, "list");
        let expected: Vec<String> = command_names()
            .into_iter()
            .filter(|c| c.starts_with('m'))
            .map(str::to_string)
            .collect();
        assert_eq!(result.items, expected);
    }

    #[test]
    fn completion_never_rewrites_a_valid_command_into_a_different_one() {
        // The dangerous failure: a command that exists, typed exactly, gets
        // changed into something else. So a name may complete to itself or do
        // nothing — it may never complete to another command.
        //
        // Some names legitimately do nothing, because they are a strict prefix
        // of another ("who" and "whoami" share nothing past "who"), which is
        // what every shell does.
        for name in crate::registry::all_names() {
            let result = complete(&SystemState::default(), name, 0);
            if result.action == "insert" {
                assert_eq!(
                    result.value.trim_end(),
                    name,
                    "completing {} produced {}",
                    name,
                    result.value
                );
            } else {
                assert_eq!(result.action, "none", "{} produced {}", name, result.action);
            }
        }
    }

    #[test]
    fn completion_offers_nothing_the_shell_cannot_run() {
        let routed: Vec<String> = crate::registry::all_names().map(str::to_string).collect();
        for name in command_names() {
            assert!(routed.contains(&name.to_string()), "completer offers unknown command {}", name);
        }
    }

    #[test]
    fn a_prefix_with_nothing_in_common_lists_on_the_second_press() {
        // "m" matches mail/msg/message/matrix/motd, which share nothing past
        // the "m", so the first press has nothing to add and the second lists.
        let state = SystemState::default();
        assert_eq!(complete(&state, "m", 0).action, "none");
        assert_eq!(complete(&state, "m", 1).action, "list");
    }

    #[test]
    fn a_prefix_with_a_shared_part_extends_first_and_lists_second() {
        let mut state = state_with_one_post();
        for slug in ["alpha", "alpine"] {
            let mut page = Page::default();
            page.slug = slug.to_string();
            state.pages.push(page);
        }
        assert_eq!(complete(&state, "cat /pages/al", 0).action, "prefix");
        // Already extended, so the next press lists rather than repeating.
        assert_eq!(complete(&state, "cat /pages/alp", 1).action, "list");
    }

    #[test]
    fn a_path_prefix_grows_to_the_common_part() {
        let mut state = state_with_one_post();
        for slug in ["alpha", "alpine"] {
            let mut page = Page::default();
            page.slug = slug.to_string();
            state.pages.push(page);
        }
        let result = complete(&state, "cat /pages/al", 0);
        assert_eq!(result.action, "prefix");
        assert_eq!(result.value, "cat /pages/alp");
    }

    #[test]
    fn a_directory_match_gets_a_slash() {
        let result = complete(&SystemState::default(), "cd /po", 0);
        assert_eq!(result.action, "insert");
        assert_eq!(result.value, "cd /posts/");
    }

    #[test]
    fn a_file_match_gets_a_space() {
        let result = complete(&state_with_one_post(), "cat /posts/hel", 0);
        assert_eq!(result.action, "insert");
        assert_eq!(result.value, "cat /posts/hello ");
    }

    #[test]
    fn completion_looks_in_the_current_directory_not_only_the_root() {
        // "cat hel" from "/" has nothing to match, because posts live in
        // /posts. Getting this wrong is how a completer looks broken.
        let mut state = state_with_one_post();
        assert_eq!(complete(&state, "cat hel", 0).action, "none");

        state.cwd = "/posts".to_string();
        let result = complete(&state, "cat hel", 0);
        assert_eq!(result.action, "insert");
        assert_eq!(result.value, "cat hello ");
    }

    #[test]
    fn a_command_that_takes_no_path_does_not_complete_one() {
        let state = state_with_one_post();
        assert_eq!(complete(&state, "whoami he", 0).action, "none");
    }

    #[test]
    fn no_matches_do_nothing() {
        let result = complete(&state_with_one_post(), "zzz", 0);
        assert_eq!(result.action, "none");
    }

    #[test]
    fn suggest_returns_only_the_remainder() {
        let state = SystemState::default();
        assert_eq!(suggest(&state, "whoa"), "mi");
        assert_eq!(suggest(&state, "whoami"), "");
        assert_eq!(suggest(&state, ""), "");
    }

    #[test]
    fn suggest_shows_the_common_part_rather_than_guessing_one() {
        let mut state = state_with_one_post();
        for slug in ["alpha", "alpine"] {
            let mut page = Page::default();
            page.slug = slug.to_string();
            state.pages.push(page);
        }
        // "alpha" and "alpine" share "alp"; suggesting "alpha" outright would
        // be a coin flip, suggesting "alp" is true of both.
        assert_eq!(suggest(&state, "cat /pages/al"), "p");

        state.cwd = "/posts".to_string();
        assert_eq!(suggest(&state, "cat hel"), "lo");
    }

    #[test]
    fn suggest_is_empty_for_a_command_with_no_extension() {
        let state = SystemState::default();
        // "m" has candidates but nothing to add past the "m".
        assert_eq!(suggest(&state, "m"), "");
    }
}
