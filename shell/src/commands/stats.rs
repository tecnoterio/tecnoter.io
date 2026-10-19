use crate::state::SystemState;

/// Summarises the node. `help` used to advertise this command and nothing
/// dispatched it, so it was one of the things "command not found" could be
/// blamed on.
pub fn handle(state: &SystemState) -> String {
    let info = &state.system_info;
    // From the same list `who` and `uptime` read, rather than a count invented
    // from the number of posts.
    let online = state.online_sessions().len();
    vec![
        format!("Node:          {}", info.node_name),
        format!("Software:      ttsh-rust {}", state.version),
        format!("Uptime:        {}", info.uptime),
        format!("Load average:  {}", info.load_average),
        format!(
            "Current user:  {} ({})",
            state.current_user, state.login_state
        ),
        format!("Working dir:   {}", state.cwd),
        format!(
            "Posts / pages: {} / {}",
            state.posts.len(),
            state.pages.len()
        ),
        format!(
            "Tags:          {}",
            unique(&state.posts, &state.pages, true)
        ),
        format!(
            "Categories:    {}",
            unique(&state.posts, &state.pages, false)
        ),
        format!("Fortunes:      {}", state.fortunes.len()),
        format!("Users online:  {}", online),
    ]
    .join("\n")
}

fn unique(posts: &[crate::state::Post], pages: &[crate::state::Page], tags: bool) -> String {
    let mut all: Vec<&str> = posts
        .iter()
        .flat_map(|p| {
            if tags { &p.tags } else { &p.categories }
                .iter()
                .map(String::as_str)
        })
        .chain(pages.iter().flat_map(|p| {
            if tags { &p.tags } else { &p.categories }
                .iter()
                .map(String::as_str)
        }))
        .collect();
    all.sort_unstable();
    all.dedup();
    all.len().to_string()
}
