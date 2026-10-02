use crate::state::SystemState;

/// The message of the day.
///
/// The suggestion used to be printed twice — once from the site's configuration
/// and again as a hardcoded line — and it recommended `logout`, which only the
/// command-line build has. Following the message of the day produced a
/// "command not found", which is a poor advertisement for the message of the day.
///
/// The biography, when the site publishes one, is the first thing a visitor
/// reads. It was written into `data/site_content.toml` and never reached here,
/// while this command's own manual entry claimed to include it.
pub fn handle(state: &SystemState) -> String {
    let suggestion = state.system_info.motd_suggestion.trim();
    let suggestion = if suggestion.is_empty() {
        "Type 'help' to see the available commands.".to_string()
    } else {
        suggestion.to_string()
    };

    let bio = state.system_info.bio.trim();
    let biography = if bio.is_empty() {
        "Type 'cat bio' to read the company biology.".to_string()
    } else {
        format!("{}\n", bio)
    };

    format!(
        "SYSTEM SHELL READY\n\
         Authentication successful.\n\
         Last login: {} from 127.0.0.1\n\n\
         Welcome to tecnoter.io, {}!\n\n\
         {}\n\
         {}\n\
         Type 'exit' to log out.\n",
        state.system_info.current_date, state.current_user, biography, suggestion
    )
}
