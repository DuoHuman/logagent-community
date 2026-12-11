//! Daily streaks with freezes, as a pure function over calendar days.
//!
//! A day counts when the user was active at least the configured time.
//! Walking from the first recorded day to today:
//! * a counting day extends the streak; every 7th day of a streak earns a
//!   freeze (at most [`MAX_FREEZES`] are kept);
//! * a day that does not count uses a freeze when one is available and a
//!   streak is running (the streak is kept but does not grow), otherwise
//!   the streak ends;
//! * today never ends a streak: it is still in progress.

use chrono::NaiveDate;
use std::collections::BTreeSet;

pub const MAX_FREEZES: u32 = 2;
pub const DAYS_PER_FREEZE: u32 = 7;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct StreakResult {
    pub current: u32,
    pub best: u32,
    pub freezes: u32,
    /// Days saved by a freeze.
    pub frozen_days: Vec<NaiveDate>,
    /// Every counting day with the streak length it reached.
    pub counted: Vec<(NaiveDate, u32)>,
}

/// `qualified`: days that count. `first`: the first day with any record
/// (days before it are ignored). `today`: the local date now.
pub fn compute(
    qualified: &BTreeSet<NaiveDate>,
    first: Option<NaiveDate>,
    today: NaiveDate,
) -> StreakResult {
    let mut r = StreakResult::default();
    let Some(start) = first.or_else(|| qualified.iter().next().copied()) else {
        return r;
    };
    let mut day = start;
    while day <= today {
        if qualified.contains(&day) {
            r.current += 1;
            r.best = r.best.max(r.current);
            if r.current % DAYS_PER_FREEZE == 0 {
                r.freezes = (r.freezes + 1).min(MAX_FREEZES);
            }
            r.counted.push((day, r.current));
        } else if day < today {
            if r.current > 0 && r.freezes > 0 {
                r.freezes -= 1;
                r.frozen_days.push(day);
            } else {
                r.current = 0;
            }
        }
        match day.succ_opt() {
            Some(next) => day = next,
            None => break,
        }
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(n: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 3, 1).unwrap() + chrono::Days::new(n as u64)
    }

    fn set(days: &[u32]) -> BTreeSet<NaiveDate> {
        days.iter().map(|n| d(*n)).collect()
    }

    #[test]
    fn consecutive_days_and_today_in_progress() {
        let q = set(&[0, 1, 2]);
        let r = compute(&q, Some(d(0)), d(3));
        assert_eq!((r.current, r.best, r.freezes), (3, 3, 0));
        let r = compute(&q, Some(d(0)), d(4)); // day 3 missed, no freeze
        assert_eq!((r.current, r.best), (0, 3));
    }

    #[test]
    fn freezes_are_earned_every_seven_days_capped_and_used() {
        let q: Vec<u32> = (0..21).collect();
        let q = set(&q);
        let r = compute(&q, Some(d(0)), d(20));
        assert_eq!(r.current, 21);
        assert_eq!(r.freezes, 2, "earned at 7, 14, 21, capped at 2");
        // Two missed days are saved, the third ends the streak.
        let r = compute(&q, Some(d(0)), d(23));
        assert_eq!(r.current, 21);
        assert_eq!(r.frozen_days, [d(21), d(22)]);
        assert_eq!(r.freezes, 0);
        let r = compute(&q, Some(d(0)), d(24));
        assert_eq!((r.current, r.best), (0, 21));
    }

    #[test]
    fn a_frozen_day_keeps_but_does_not_grow_the_streak() {
        let mut days: Vec<u32> = (0..7).collect();
        days.extend([8, 9]); // day 7 missed
        let r = compute(&set(&days), Some(d(0)), d(9));
        assert_eq!(r.frozen_days, [d(7)]);
        assert_eq!(r.current, 9);
        assert_eq!(r.counted.last(), Some(&(d(9), 9)));
    }

    #[test]
    fn empty_and_gaps_before_the_first_day() {
        let r = compute(&BTreeSet::new(), None, d(5));
        assert_eq!(r, StreakResult::default());
        let r = compute(&set(&[3]), Some(d(0)), d(3));
        assert_eq!(r.current, 1);
    }
}
