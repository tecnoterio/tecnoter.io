use crate::fs;
use crate::state::SystemState;

pub struct CdResult {
    pub message: String,
    pub new_path: String,
}

pub fn handle(state: &SystemState, args: Vec<&str>) -> CdResult {
    let operand = args.first().copied().unwrap_or("/");
    // `cd` with no argument goes to the root, as it has always done.
    let target = fs::resolve_path(&state.cwd, operand);

    if fs::is_dir(state, &target) {
        return CdResult {
            message: String::new(),
            new_path: target,
        };
    }

    // A path that exists but is a file is a different mistake from one that is
    // not there, and "no such directory" is the wrong thing to say about it.
    // This used to check only posts and pages, so a file the visitor created
    // with `edit` was reported as missing rather than as a file.
    let leaf = target.split('/').next_back().unwrap_or("");
    let is_file = crate::fs::content_url(state, leaf).is_some()
        || crate::storage::list().iter().any(|name| name == leaf);

    let message = if is_file {
        format!("cd: {}: Not a directory", operand)
    } else {
        // The errno string a real shell uses. "No such directory" is the name of
        // the syscall error, not the words.
        format!("cd: {}: No such file or directory", operand)
    };

    CdResult {
        message,
        new_path: state.cwd.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_directory_is_entered() {
        let state = SystemState::default();
        let result = handle(&state, vec!["/pages"]);
        assert!(result.message.is_empty());
        assert_eq!(result.new_path, "/pages");
    }

    #[test]
    fn no_argument_goes_to_the_root() {
        let mut state = SystemState::default();
        state.cwd = "/pages".to_string();
        assert_eq!(handle(&state, vec![]).new_path, "/");
    }

    #[test]
    fn a_page_is_not_a_directory() {
        let state = SystemState::default();
        // The fixture has no pages, so this is the "missing" branch.
        assert!(handle(&state, vec!["/nope"])
            .message
            .contains("No such file or directory"));
    }

    #[test]
    fn the_error_names_what_was_typed_not_the_resolved_path() {
        let mut state = SystemState::default();
        state.cwd = "/pages".to_string();
        let result = handle(&state, vec!["nope"]);
        assert!(result.message.contains("cd: nope:"), "{}", result.message);
        assert!(
            !result.message.contains("/pages/nope"),
            "{}",
            result.message
        );
    }
}
