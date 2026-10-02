use crate::state::SystemState;

/// The sessions come from one list in `SystemState`, so this cannot disagree
/// with `uptime` or `stats` about how many people are logged on.
pub fn handle(state: &SystemState) -> String {
    let sessions = state.online_sessions();
    let mut out = String::from("NAME     LINE         FROM\n");
    for session in &sessions {
        out.push_str(&format!(
            "{:<8} {:<12} {}\n",
            session.user, session.line, session.from
        ));
    }
    out.push_str(&format!("\n{} user(s)\n", sessions.len()));
    out
}
