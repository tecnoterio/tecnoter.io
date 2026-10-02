use crate::state::SystemState;

pub fn handle(state: &SystemState) -> String {
    state.cwd.clone()
}
