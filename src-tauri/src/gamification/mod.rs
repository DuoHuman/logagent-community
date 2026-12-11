//! XP, levels, daily streaks with freezes, and achievements.
//!
//! Nothing here looks at what the user worked on: XP comes from active
//! time, completed breaks, streak days and achievements only.
//!
//! Everything is derived from the database. [`engine::refresh`] recomputes
//! per-day active time, the streak and the achievements and writes XP to
//! `cm_xp_ledger`, whose `(source, ref)` key makes every grant idempotent:
//! a restart or a second refresh never grants twice.

pub mod achievements;
pub mod engine;
pub mod levels;
pub mod store;
pub mod streak;
pub mod toast;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GamificationConfig {
    /// Level-up and achievement events and sounds. The numbers are kept
    /// either way.
    pub enabled: bool,
    /// A day counts for the streak with at least this much active time.
    pub streak_min_active_minutes: u32,
    /// Show a toast for an unlocked achievement or a new level (in the
    /// window, or as a small popup while the window is hidden). Sounds
    /// have their own switch (`breaks.sounds`).
    pub toasts: bool,
}

impl Default for GamificationConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            streak_min_active_minutes: 60,
            toasts: true,
        }
    }
}

impl GamificationConfig {
    pub fn sanitized(mut self) -> Self {
        self.streak_min_active_minutes = self.streak_min_active_minutes.clamp(1, 16 * 60);
        self
    }
}

/// XP amounts.
pub mod xp {
    use crate::breaks::BreakKind;

    /// One XP per this many active minutes ...
    pub const ACTIVE_MINUTES_PER_XP: i64 = 5;
    /// ... up to this much per day.
    pub const ACTIVE_DAILY_CAP: i64 = 48;
    /// A streak day: base plus a bonus per streak day, capped.
    pub const STREAK_BASE: i64 = 10;
    pub const STREAK_PER_DAY: i64 = 2;
    pub const STREAK_BONUS_DAYS: i64 = 10;

    pub fn break_completed(kind: BreakKind) -> i64 {
        match kind {
            BreakKind::Micro => 2,
            BreakKind::Short => 10,
            BreakKind::Long => 25,
        }
    }

    pub fn active(active_ms: i64) -> i64 {
        (active_ms / 60_000 / ACTIVE_MINUTES_PER_XP).clamp(0, ACTIVE_DAILY_CAP)
    }

    pub fn streak_day(streak_len: u32) -> i64 {
        STREAK_BASE + STREAK_PER_DAY * (streak_len as i64).min(STREAK_BONUS_DAYS)
    }
}

/// Ledger sources.
pub mod source {
    pub const ACTIVE: &str = "active";
    pub const BREAK: &str = "break";
    pub const STREAK: &str = "streak";
    pub const ACHIEVEMENT: &str = "achievement";
}

/// Hook for other features: report that something happened once (for
/// example `MILESTONE_CALENDAR_IMPORT` after a calendar file was imported).
/// The next refresh turns it into an achievement.
pub use store::{mark_milestone, MILESTONE_CALENDAR_IMPORT};
