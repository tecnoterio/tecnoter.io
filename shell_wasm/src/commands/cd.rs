use crate::fs;
use crate::state::SystemState;

pub struct CdResult {
    pub message: String,
    pub new_path: String,
}

pub fn handle(state: &SystemState, args: Vec<&str>) -> CdResult {
    let target = match args.first() {
        // `cd` with no argument goes to the root, as it has always done.
        None => "/".to_string(),
        Some(path) => fs::resolve_path(&state.cwd, path),
    };

    if fs::is_dir(state, &target) {
        return CdResult { message: String::new(), new_path: target };
    }

    // A path that exists but is a file is a different mistake from one that is
    // not there, and "no such directory" is the wrong thing to say about it.
    let leaf = target.split('/').last().unwrap_or("");
    let exists = crate::fs::content_url(state, leaf).is_some();

    let message = if exists {
        format!("cd: {}: Not a directory", args[0])
    } else {
        format!("cd: {}: No such directory", args[0])
    };

    CdResult { message, new_path: state.cwd.clone() }
}
