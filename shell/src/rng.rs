//! Randomness, and only randomness.
//!
//! The browser host asks `Math.random`. The command line cannot ask anything
//! of the browser, so `Native` uses a small seeded generator. Either way a
//! `fortune` picks one.

/// A number in [0, 1), from whichever host is running the kernel.
pub fn random() -> f64 {
    crate::host::host().random()
}

/// The command line's generator: xorshift64*, seeded from the clock on first use.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn native_random() -> f64 {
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
