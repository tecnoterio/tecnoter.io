use crate::state::SystemState;

pub fn handle(state: &SystemState) -> String {
    format!(
        "up {},  {} user(s),  load average: {}",
        state.system_info.uptime,
        state.online_sessions().len(),
        state.system_info.load_average
    )
}
