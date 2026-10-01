use crate::clock;
use crate::state::SystemState;

pub fn handle(_state: &SystemState) -> String {
    clock::now_string()
}
