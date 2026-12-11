//! Timer breaks: micro, short and long breaks counted on active
//! (non-away) time.
//!
//! * [`scheduler`] is a pure state machine: it is fed ticks (time, OS idle
//!   time, away/paused/full-screen/do-not-disturb flags) and user actions,
//!   and returns effects (warning, started, ended). No clock, no OS, no I/O.
//! * [`store`] writes the outcome of every break to `cm_break_history`.
//! * The Tauri wiring (window, events, tray) lives in the binary.

pub mod config;
pub mod scheduler;
pub mod schema;
pub mod store;

use serde::{Deserialize, Serialize};

/// Break kinds, ordered by size: a larger kind wins when two are due
/// together and resets the smaller ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BreakKind {
    Micro,
    Short,
    Long,
}

impl BreakKind {
    pub const ALL: [BreakKind; 3] = [BreakKind::Micro, BreakKind::Short, BreakKind::Long];

    pub fn as_str(self) -> &'static str {
        match self {
            BreakKind::Micro => "micro",
            BreakKind::Short => "short",
            BreakKind::Long => "long",
        }
    }

    pub fn parse(value: &str) -> Option<BreakKind> {
        match value.trim().to_ascii_lowercase().as_str() {
            "micro" => Some(BreakKind::Micro),
            "short" => Some(BreakKind::Short),
            "long" => Some(BreakKind::Long),
            _ => None,
        }
    }

    fn index(self) -> usize {
        self as usize
    }
}

/// How a break ended. Exactly one history row is written per break, with
/// the final outcome and how many times it was postponed before that.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// The countdown ran to the end.
    Completed,
    /// Skipped from the warning or from the break window.
    Skipped,
    /// Postponed and then dropped before it ran again (for example the
    /// user was away long enough, or breaks were turned off).
    Postponed,
    /// "Finish early" or the break window was closed.
    FinishedEarly,
}

impl Outcome {
    pub const ALL: [Outcome; 4] = [
        Outcome::Completed,
        Outcome::Skipped,
        Outcome::Postponed,
        Outcome::FinishedEarly,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Outcome::Completed => "completed",
            Outcome::Skipped => "skipped",
            Outcome::Postponed => "postponed",
            Outcome::FinishedEarly => "finished_early",
        }
    }

    pub fn parse(value: &str) -> Option<Outcome> {
        Outcome::ALL.into_iter().find(|o| o.as_str() == value)
    }
}

/// Sound keys sent with events. The files are `ui/sounds/<key>.mp3`.
pub mod sounds {
    pub const BREAK_WARNING: &str = "break-warning";
    pub const BREAK_START: &str = "break-start";
    pub const BREAK_END: &str = "break-end";
    pub const ACHIEVEMENT: &str = "achievement";
    pub const LEVEL_UP: &str = "level-up";
    pub const STREAK: &str = "streak";
}
