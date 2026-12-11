//! Away-from-keyboard decisions from OS idle time only.
//!
//! The OS reports how long ago the last keyboard or mouse input happened.
//! Idle time at or above the threshold means away. An away period starts at
//! the moment of the last input (the usual ActivityWatch meaning), but never
//! before the end of what was already recorded, and ends at the first new
//! input.

/// Away when idle time reached the threshold.
pub fn is_away(idle_ms: i64, threshold_ms: i64) -> bool {
    idle_ms >= threshold_ms
}

/// Start of an away period noticed at `now`: the last input moment,
/// clamped to `[floor, now]` so it never overlaps recorded time.
pub fn away_start(now: i64, idle_ms: i64, floor: i64) -> i64 {
    (now - idle_ms.max(0)).max(floor).min(now)
}

/// End of an away period that is over at `now`: the moment of the new
/// input, clamped to `[start, now]`.
pub fn away_end(now: i64, idle_ms: i64, start: i64) -> i64 {
    (now - idle_ms.max(0)).max(start).min(now)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn threshold_is_inclusive() {
        assert!(!is_away(179_999, 180_000));
        assert!(is_away(180_000, 180_000));
        assert!(is_away(600_000, 180_000));
    }

    #[test]
    fn start_is_the_last_input_moment() {
        assert_eq!(away_start(1_000_000, 180_000, 0), 820_000);
    }

    #[test]
    fn start_never_goes_before_recorded_time() {
        // A segment was already written up to 900_000.
        assert_eq!(away_start(1_000_000, 180_000, 900_000), 900_000);
        // Floor in the future (clock oddity) is capped at now.
        assert_eq!(away_start(1_000_000, 0, 2_000_000), 1_000_000);
    }

    #[test]
    fn end_is_the_new_input_moment() {
        assert_eq!(away_end(1_000_000, 500, 800_000), 999_500);
        assert_eq!(away_end(1_000_000, 900_000, 800_000), 800_000);
    }
}
