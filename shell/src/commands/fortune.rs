use crate::rng;
use crate::state::{Fortune, SystemState};

pub fn handle(state: &SystemState) -> String {
    if state.fortunes.is_empty() {
        return "Uplink silent (no fortunes loaded).".to_string();
    }

    let fortune = rng::pick(state.fortunes.len())
        .and_then(|idx| state.fortunes.get(idx))
        .cloned()
        .unwrap_or_else(|| Fortune {
            text: "Uplink silent.".to_string(),
        });

    format!("\nNODE WISDOM: {}", fortune.text)
}
