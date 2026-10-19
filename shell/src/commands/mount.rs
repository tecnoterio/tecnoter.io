use crate::state::SystemState;

/// Report where things come from, and which storage the visitor is writing to.
///
/// `ls` will happily list content, but it cannot say whether a file came from
/// the build, from this machine's disk, or from the visitor's own browser. On a
/// site with two storage backends behind the same shell, that is worth knowing
/// before you `rm` something.
pub fn handle(state: &SystemState) -> String {
    let stored = crate::storage::list();

    let mut out = vec![
        format!("{:<22} {}", "content", "zola build -> public/ (read-only)"),
        format!(
            "{:<22} {}",
            "page bodies", "public/<section>/<slug>/index.json"
        ),
        format!("{:<22} {}", "markdown", "public/<section>/<slug>/index.md"),
    ];

    if cfg!(target_arch = "wasm32") {
        out.push(format!(
            "{:<22} {}",
            "your files", "browser localStorage (tecnoter_file_*)"
        ));
    } else {
        out.push(format!(
            "{:<22} {}",
            "your files", "this machine, .tt-files/"
        ));
    }

    out.push(String::new());
    out.push(format!("{:<22} {}", "host", &state.system_info.node_name));
    out.push(format!("{:<22} {}", "version", &state.version));
    out.push(format!("{:<22} {}", "user", &state.current_user));
    out.push(format!("{:<22} {}", "cwd", &state.cwd));
    out.push(format!(
        "{:<22} {}",
        "content loaded",
        format_args!(
            "{} post(s), {} page(s)",
            state.posts.len(),
            state.pages.len()
        )
    ));
    out.push(String::new());

    if stored.is_empty() {
        out.push("No files of your own yet. `edit notes.txt` to make one.".to_string());
    } else {
        out.push(format!("Your files: {}", stored.join("  ")));
    }

    out.join("\n")
}
