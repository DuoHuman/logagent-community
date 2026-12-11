//! Achievement definitions and their evaluation from plain numbers.

use serde::Serialize;

/// What an achievement measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Metric {
    /// Days with any recorded activity.
    DaysTracked,
    Level,
    BestStreak,
    FreezesUsed,
    BreaksCompleted,
    MicroCompleted,
    ShortCompleted,
    LongCompleted,
    /// Days with at least four breaks, all completed.
    PerfectBreakDays,
    ActiveHours,
    /// Category rules the user wrote.
    UserCategoryRules,
    /// Calendar (ICS) imports reported through the hook.
    CalendarImports,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Def {
    pub id: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub metric: Metric,
    pub target: i64,
    pub xp: i64,
}

const fn def(
    id: &'static str,
    title: &'static str,
    description: &'static str,
    metric: Metric,
    target: i64,
    xp: i64,
) -> Def {
    Def {
        id,
        title,
        description,
        metric,
        target,
        xp,
    }
}

/// The full list. Ids are stored in the database: never rename one.
pub const ALL: &[Def] = &[
    def(
        "first_day",
        "Day one",
        "Record your first day",
        Metric::DaysTracked,
        1,
        10,
    ),
    def(
        "week_tracked",
        "A week on record",
        "Record activity on 7 days",
        Metric::DaysTracked,
        7,
        25,
    ),
    def(
        "month_tracked",
        "A month on record",
        "Record activity on 30 days",
        Metric::DaysTracked,
        30,
        75,
    ),
    def("level_5", "Level 5", "Reach level 5", Metric::Level, 5, 50),
    def(
        "level_10",
        "Level 10",
        "Reach level 10",
        Metric::Level,
        10,
        100,
    ),
    def(
        "level_25",
        "Level 25",
        "Reach level 25",
        Metric::Level,
        25,
        250,
    ),
    def(
        "streak_3",
        "Warming up",
        "Keep a 3-day streak",
        Metric::BestStreak,
        3,
        20,
    ),
    def(
        "streak_7",
        "Full week",
        "Keep a 7-day streak",
        Metric::BestStreak,
        7,
        50,
    ),
    def(
        "streak_30",
        "Habit formed",
        "Keep a 30-day streak",
        Metric::BestStreak,
        30,
        150,
    ),
    def(
        "streak_100",
        "Hundred days",
        "Keep a 100-day streak",
        Metric::BestStreak,
        100,
        400,
    ),
    def(
        "freeze_saved",
        "Saved by a freeze",
        "A freeze kept your streak alive",
        Metric::FreezesUsed,
        1,
        20,
    ),
    def(
        "first_break",
        "First pause",
        "Complete your first break",
        Metric::BreaksCompleted,
        1,
        10,
    ),
    def(
        "breaks_50",
        "Regular rests",
        "Complete 50 breaks",
        Metric::BreaksCompleted,
        50,
        50,
    ),
    def(
        "breaks_250",
        "Well rested",
        "Complete 250 breaks",
        Metric::BreaksCompleted,
        250,
        150,
    ),
    def(
        "breaks_1000",
        "Rest master",
        "Complete 1000 breaks",
        Metric::BreaksCompleted,
        1000,
        400,
    ),
    def(
        "micro_100",
        "Blink and stretch",
        "Complete 100 micro breaks",
        Metric::MicroCompleted,
        100,
        60,
    ),
    def(
        "short_50",
        "Short and sweet",
        "Complete 50 short breaks",
        Metric::ShortCompleted,
        50,
        80,
    ),
    def(
        "long_25",
        "Away from the desk",
        "Complete 25 long breaks",
        Metric::LongCompleted,
        25,
        100,
    ),
    def(
        "perfect_day",
        "Perfect day",
        "Complete every break of a day (at least 4)",
        Metric::PerfectBreakDays,
        1,
        40,
    ),
    def(
        "perfect_week",
        "Seven perfect days",
        "Have 7 perfect break days",
        Metric::PerfectBreakDays,
        7,
        120,
    ),
    def(
        "active_10h",
        "Ten hours",
        "Record 10 active hours",
        Metric::ActiveHours,
        10,
        20,
    ),
    def(
        "active_100h",
        "Hundred hours",
        "Record 100 active hours",
        Metric::ActiveHours,
        100,
        80,
    ),
    def(
        "active_1000h",
        "Thousand hours",
        "Record 1000 active hours",
        Metric::ActiveHours,
        1000,
        300,
    ),
    def(
        "first_rule",
        "Your own rules",
        "Create your first category rule",
        Metric::UserCategoryRules,
        1,
        15,
    ),
    def(
        "first_calendar",
        "Planned ahead",
        "Import a calendar (ICS) file",
        Metric::CalendarImports,
        1,
        15,
    ),
];

pub fn find(id: &str) -> Option<&'static Def> {
    ALL.iter().find(|d| d.id == id)
}

/// Current value of every metric.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Stats {
    pub days_tracked: i64,
    pub level: i64,
    pub best_streak: i64,
    pub freezes_used: i64,
    pub breaks_completed: i64,
    pub micro_completed: i64,
    pub short_completed: i64,
    pub long_completed: i64,
    pub perfect_break_days: i64,
    pub active_hours: i64,
    pub user_category_rules: i64,
    pub calendar_imports: i64,
}

impl Stats {
    pub fn value(&self, m: Metric) -> i64 {
        match m {
            Metric::DaysTracked => self.days_tracked,
            Metric::Level => self.level,
            Metric::BestStreak => self.best_streak,
            Metric::FreezesUsed => self.freezes_used,
            Metric::BreaksCompleted => self.breaks_completed,
            Metric::MicroCompleted => self.micro_completed,
            Metric::ShortCompleted => self.short_completed,
            Metric::LongCompleted => self.long_completed,
            Metric::PerfectBreakDays => self.perfect_break_days,
            Metric::ActiveHours => self.active_hours,
            Metric::UserCategoryRules => self.user_category_rules,
            Metric::CalendarImports => self.calendar_imports,
        }
    }
}

/// Achievements reached by `stats`.
pub fn reached(stats: &Stats) -> impl Iterator<Item = &'static Def> + '_ {
    ALL.iter().filter(|d| stats.value(d.metric) >= d.target)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn ids_are_unique_and_the_list_has_a_sane_size() {
        let ids: HashSet<_> = ALL.iter().map(|d| d.id).collect();
        assert_eq!(ids.len(), ALL.len());
        assert!((15..=30).contains(&ALL.len()));
        assert!(ALL.iter().all(|d| d.target > 0 && d.xp > 0));
        assert_eq!(find("streak_7").unwrap().target, 7);
    }

    #[test]
    fn thresholds() {
        let s = Stats {
            breaks_completed: 50,
            best_streak: 6,
            level: 5,
            ..Stats::default()
        };
        let got: Vec<_> = reached(&s).map(|d| d.id).collect();
        assert_eq!(got, ["level_5", "streak_3", "first_break", "breaks_50"]);
    }
}
