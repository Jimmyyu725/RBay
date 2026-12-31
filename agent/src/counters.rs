//! Turns monotonically increasing per-device byte counters into deltas.

use std::collections::HashMap;

#[derive(Default)]
pub struct CounterSet {
    previous: HashMap<String, [u64; 2]>,
}

impl CounterSet {
    /// Returns the summed increase since the previous call.
    ///
    /// A device seen for the first time only sets its baseline, and a counter
    /// that went backwards (device reset) counts as zero, so neither can
    /// produce a false spike.
    pub fn advance(&mut self, current: HashMap<String, [u64; 2]>) -> [u64; 2] {
        let mut delta = [0u64; 2];
        for (name, now) in &current {
            if let Some(before) = self.previous.get(name) {
                for i in 0..2 {
                    delta[i] = delta[i].saturating_add(now[i].saturating_sub(before[i]));
                }
            }
        }
        self.previous = current;
        delta
    }
}

/// Bytes per second, or zero when the interval is too short to be meaningful.
pub fn rate(bytes: u64, seconds: f64) -> f64 {
    if seconds < 0.05 { 0.0 } else { round1(bytes as f64 / seconds) }
}

pub fn round1(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(items: &[(&str, u64, u64)]) -> HashMap<String, [u64; 2]> {
        items.iter().map(|(n, a, b)| (n.to_string(), [*a, *b])).collect()
    }

    #[test]
    fn first_reading_is_a_baseline() {
        let mut counters = CounterSet::default();
        assert_eq!(counters.advance(set(&[("a", 1_000_000, 5)])), [0, 0]);
        assert_eq!(counters.advance(set(&[("a", 1_000_100, 7)])), [100, 2]);
    }

    #[test]
    fn hotplug_and_reset_do_not_spike() {
        let mut counters = CounterSet::default();
        counters.advance(set(&[("a", 100, 100)]));
        assert_eq!(counters.advance(set(&[("a", 110, 100), ("b", 9_999, 9_999)])), [10, 0]);
        assert_eq!(counters.advance(set(&[("a", 3, 105), ("b", 10_000, 9_999)])), [1, 5]);
        assert_eq!(counters.advance(set(&[("a", 4, 105)])), [1, 0]);
        assert_eq!(counters.advance(set(&[("a", 4, 105), ("b", 50_000, 0)])), [0, 0]);
    }

    #[test]
    fn rate_uses_real_elapsed_time() {
        assert_eq!(rate(1000, 2.0), 500.0);
        assert_eq!(rate(36_000, 3600.0), 10.0);
        assert_eq!(rate(1000, 0.0), 0.0);
    }
}
