//! Randomness, and only randomness.
//!
//! The browser build gets its entropy from `Math.random`. The CLI build cannot:
//! `js_sys` compiles everywhere but does nothing off the web, so a `fortune`
//! picked on the terminal would panic rather than pick one. A small seeded
//! generator keeps the shell's commands working in both places.

#[cfg(target_arch = "wasm32")]
pub fn random() -> f64 {
    js_sys::Math::random()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn random() -> f64 {
    use std::cell::Cell;
    use std::time::{SystemTime, UNIX_EPOCH};

    thread_local! {
        // xorshift64*. Seeded from the clock on first use, because a shell that
        // repeats the same fortune on every run is not much of a shell.
        static STATE: Cell<u64> = const { Cell::new(0) };
    }

    STATE.with(|state| {
        let mut s = state.get();
        if s == 0 {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(0x9E3779B97F4A7C15);
            // Avoid a zero state, whatever the clock said.
            s = nanos | 1;
        }
        s ^= s >> 12;
        s ^= s << 25;
        s ^= s >> 27;
        state.set(s);

        // Top 53 bits, matching the f64 mantissa Math.random() also uses.
        ((s.wrapping_mul(0x2545F4914F6CDD1D) >> 11) as f64) / ((1u64 << 53) as f64)
    })
}

/// Pick an index into `len` items, or `None` when there are none.
pub fn pick(len: usize) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let index = (random() * len as f64).floor() as usize;
    Some(index.min(len - 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn random_stays_in_range() {
        for _ in 0..1000 {
            let r = random();
            assert!((0.0..1.0).contains(&r), "random out of range: {}", r);
        }
    }

    #[test]
    fn pick_never_overflows_a_short_list() {
        for _ in 0..1000 {
            assert!(pick(3).unwrap() < 3);
        }
    }

    #[test]
    fn pick_of_nothing_is_nothing() {
        assert!(pick(0).is_none());
    }
}
