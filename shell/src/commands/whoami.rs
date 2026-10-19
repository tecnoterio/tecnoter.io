use crate::state::SystemState;

pub fn handle(state: &SystemState) -> String {
    // Every field came from a literal here, so the command reported
    // AUTHENTICATED even when the session was not, and a shell version that
    // disagreed with the one `stats` and `mount` print.
    let status = if state.is_authenticated {
        "AUTHENTICATED"
    } else {
        "UNAUTHENTICATED"
    };
    format!(
        "User: {}\nHost: tecnoter.io\nShell: ttsh-rust {}\nStatus: {status}\nProtocol: ENCRYPTED-WASM/1.0",
        state.current_user, state.version
    )
}
