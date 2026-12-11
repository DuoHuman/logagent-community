//! One refresh: recompute days, streak, XP and achievements from the
//! database, and build the views the UI asks for.

use super::achievements::{self, Stats};
use super::levels::{self, LevelInfo};
use super::store::{day_start, local_date, MILESTONE_CALENDAR_IMPORT};
use super::streak::{self, StreakResult};
use super::{source, xp, GamificationConfig};
use crate::db::Database;
use chrono::{NaiveDate, TimeZone};
use serde::Serialize;
use std::collections::BTreeSet;

/// A day needs at least this many breaks to be a "perfect" one.
pub const PERFECT_DAY_MIN_BREAKS: usize = 4;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Profile {
    #[serde(flatten)]
    pub level: LevelInfo,
    pub streak: u32,
    pub best_streak: u32,
    pub freezes: u32,
    pub max_freezes: u32,
    pub freezes_used: u32,
    pub today_active_minutes: i64,
    /// Today already counts for the streak.
    pub today_counts: bool,
    pub streak_min_active_minutes: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AchievementView {
    pub id: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub xp: i64,
    pub target: i64,
    /// Current value, capped at the target.
    pub progress: i64,
    pub unlocked: bool,
    pub unlocked_at: Option<i64>,
}

/// What one refresh found.
#[derive(Debug, Clone, PartialEq)]
pub struct Refresh {
    pub profile: Profile,
    /// Achievements unlocked by this refresh.
    pub unlocked: Vec<&'static achievements::Def>,
    /// Today's streak day was granted by this refresh (it just counted).
    pub streak_extended: bool,
}

fn qualifying_days(days: &[(NaiveDate, i64)], min_minutes: u32) -> BTreeSet<NaiveDate> {
    let min_ms = min_minutes as i64 * 60_000;
    days.iter()
        .filter(|(_, ms)| *ms >= min_ms)
        .map(|(d, _)| *d)
        .collect()
}

struct Computed {
    days: Vec<(NaiveDate, i64)>,
    streak: StreakResult,
    today: NaiveDate,
}

fn compute<Tz: TimeZone>(
    db: &Database,
    cfg: &GamificationConfig,
    tz: &Tz,
    now: i64,
) -> rusqlite::Result<Computed> {
    let days = db.active_days()?;
    let today = local_date(tz, now);
    let first = days.iter().find(|(_, ms)| *ms > 0).map(|(d, _)| *d);
    let streak = streak::compute(
        &qualifying_days(&days, cfg.streak_min_active_minutes),
        first,
        today,
    );
    Ok(Computed {
        days,
        streak,
        today,
    })
}

fn stats<Tz: TimeZone>(db: &Database, tz: &Tz, c: &Computed) -> rusqlite::Result<Stats> {
    let (micro, short, long) = db.completed_breaks()?;
    let active_ms: i64 = c.days.iter().map(|(_, ms)| ms).sum();
    Ok(Stats {
        days_tracked: c.days.iter().filter(|(_, ms)| *ms > 0).count() as i64,
        level: levels::level_for_xp(db.total_xp()?) as i64,
        best_streak: c.streak.best as i64,
        freezes_used: c.streak.frozen_days.len() as i64,
        breaks_completed: micro + short + long,
        micro_completed: micro,
        short_completed: short,
        long_completed: long,
        perfect_break_days: db.perfect_break_days(tz, PERFECT_DAY_MIN_BREAKS)?,
        active_hours: active_ms / 3_600_000,
        user_category_rules: db.user_category_rules()?,
        calendar_imports: db.milestone_reached(MILESTONE_CALENDAR_IMPORT)? as i64,
    })
}

fn profile(db: &Database, cfg: &GamificationConfig, c: &Computed) -> rusqlite::Result<Profile> {
    let today_ms = c
        .days
        .iter()
        .find(|(d, _)| *d == c.today)
        .map_or(0, |(_, ms)| *ms);
    Ok(Profile {
        level: levels::info(db.total_xp()?),
        streak: c.streak.current,
        best_streak: c.streak.best,
        freezes: c.streak.freezes,
        max_freezes: streak::MAX_FREEZES,
        freezes_used: c.streak.frozen_days.len() as u32,
        today_active_minutes: today_ms / 60_000,
        today_counts: today_ms >= cfg.streak_min_active_minutes as i64 * 60_000,
        streak_min_active_minutes: cfg.streak_min_active_minutes,
    })
}

/// Recompute everything and write missing or changed grants.
pub fn refresh<Tz: TimeZone>(
    db: &Database,
    cfg: &GamificationConfig,
    tz: &Tz,
    now: i64,
) -> rusqlite::Result<Refresh> {
    db.refresh_active_days(tz, now)?;
    let c = compute(db, cfg, tz, now)?;

    for (day, ms) in &c.days {
        let amount = xp::active(*ms);
        if amount > 0 {
            db.grant_xp(
                source::ACTIVE,
                &day.to_string(),
                amount,
                day_start(tz, *day),
            )?;
        }
    }
    let mut streak_extended = false;
    for (day, len) in &c.streak.counted {
        let changed = db.grant_xp(
            source::STREAK,
            &day.to_string(),
            xp::streak_day(*len),
            day_start(tz, *day),
        )?;
        streak_extended |= changed && *day == c.today;
    }
    db.grant_break_xp()?;

    // Achievements can raise the level, which can unlock more.
    let mut unlocked = Vec::new();
    for _ in 0..achievements::ALL.len() {
        let s = stats(db, tz, &c)?;
        let mut new = false;
        for def in achievements::reached(&s) {
            if db.unlock_achievement(def.id, now)? {
                unlocked.push(def);
                new = true;
            }
        }
        // Grants for every unlocked achievement (also ones whose grant was
        // lost); the ledger key keeps this idempotent.
        for (id, at) in db.unlocked_achievements()? {
            if let Some(def) = achievements::find(&id) {
                db.grant_xp(source::ACHIEVEMENT, def.id, def.xp, at)?;
            }
        }
        if !new {
            break;
        }
    }

    Ok(Refresh {
        profile: profile(db, cfg, &c)?,
        unlocked,
        streak_extended,
    })
}

/// The profile without writing anything.
pub fn read_profile<Tz: TimeZone>(
    db: &Database,
    cfg: &GamificationConfig,
    tz: &Tz,
    now: i64,
) -> rusqlite::Result<Profile> {
    profile(db, cfg, &compute(db, cfg, tz, now)?)
}

/// All achievements with progress.
pub fn achievement_views<Tz: TimeZone>(
    db: &Database,
    cfg: &GamificationConfig,
    tz: &Tz,
    now: i64,
) -> rusqlite::Result<Vec<AchievementView>> {
    let c = compute(db, cfg, tz, now)?;
    let s = stats(db, tz, &c)?;
    let unlocked = db.unlocked_achievements()?;
    Ok(achievements::ALL
        .iter()
        .map(|d| {
            let at = unlocked.get(d.id).copied();
            AchievementView {
                id: d.id,
                title: d.title,
                description: d.description,
                xp: d.xp,
                target: d.target,
                progress: if at.is_some() {
                    d.target
                } else {
                    s.value(d.metric).min(d.target)
                },
                unlocked: at.is_some(),
                unlocked_at: at,
            }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::breaks::scheduler::BreakRecord;
    use crate::breaks::{BreakKind, Outcome};
    use crate::db::events::AppEventRow;
    use chrono::FixedOffset;

    const H: i64 = 3_600_000;

    fn tz() -> FixedOffset {
        FixedOffset::east_opt(2 * 3600).unwrap()
    }

    fn day(n: u64) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 5, 1).unwrap() + chrono::Days::new(n)
    }

    /// `hours` of activity starting at 09:00 local on day `n`.
    fn work(db: &Database, n: u64, hours: i64) {
        let start = day_start(&tz(), day(n)) + 9 * H;
        db.insert_app_event(&AppEventRow {
            started_at: start,
            ended_at: start + hours * H,
            app: "code.exe".into(),
            exe_path: None,
            process_id: None,
            window_title: None,
            url: None,
            domain: None,
            category_id: None,
            productivity_score: 0.5,
        })
        .unwrap();
    }

    fn noon(n: u64) -> i64 {
        day_start(&tz(), day(n)) + 12 * H
    }

    fn cfg() -> GamificationConfig {
        GamificationConfig::default()
    }

    fn ledger_rows(db: &Database) -> i64 {
        db.conn()
            .query_row("SELECT COUNT(*) FROM cm_xp_ledger", [], |r| r.get(0))
            .unwrap()
    }

    #[test]
    fn refresh_is_idempotent() {
        let db = Database::open_in_memory().unwrap();
        for n in 0..3 {
            work(&db, n, 2);
        }
        let first = refresh(&db, &cfg(), &tz(), noon(3)).unwrap();
        let xp1 = db.total_xp().unwrap();
        let rows1 = ledger_rows(&db);
        assert!(xp1 > 0);
        assert!(!first.unlocked.is_empty());
        let again = refresh(&db, &cfg(), &tz(), noon(3)).unwrap();
        assert!(again.unlocked.is_empty());
        assert!(!again.streak_extended);
        assert_eq!(db.total_xp().unwrap(), xp1);
        assert_eq!(ledger_rows(&db), rows1);
        assert_eq!(again.profile, first.profile);
    }

    #[test]
    fn active_xp_is_capped_per_day_and_grows_through_the_day() {
        let db = Database::open_in_memory().unwrap();
        work(&db, 0, 1); // 60 min -> 12 XP
        refresh(&db, &cfg(), &tz(), noon(0)).unwrap();
        let active = |db: &Database| -> i64 {
            db.conn()
                .query_row(
                    "SELECT amount FROM cm_xp_ledger WHERE source = 'active'",
                    [],
                    |r| r.get(0),
                )
                .unwrap()
        };
        assert_eq!(active(&db), 12);
        work(&db, 0, 10); // another 10 h the same day
        refresh(&db, &cfg(), &tz(), noon(0) + 9 * H).unwrap();
        assert_eq!(active(&db), xp::ACTIVE_DAILY_CAP);
    }

    #[test]
    fn streak_and_freeze_across_local_days() {
        let db = Database::open_in_memory().unwrap();
        for n in 0..7 {
            work(&db, n, 2);
        }
        work(&db, 8, 2); // day 7 missed: saved by the freeze earned on day 6
        work(&db, 9, 0); // nothing
        let r = refresh(&db, &cfg(), &tz(), noon(9)).unwrap();
        assert_eq!(r.profile.streak, 8, "day 9 is today and still in progress");
        assert_eq!(r.profile.freezes, 0);
        assert_eq!(r.profile.freezes_used, 1);
        assert!(r.unlocked.iter().any(|d| d.id == "freeze_saved"));
        assert!(r.unlocked.iter().any(|d| d.id == "streak_7"));
        // Day 9 ends without activity, day 10 is missed too: no freeze left.
        let r = refresh(&db, &cfg(), &tz(), noon(11)).unwrap();
        assert_eq!(r.profile.streak, 0);
        assert_eq!(r.profile.best_streak, 8);
    }

    #[test]
    fn a_short_day_does_not_count_and_threshold_is_configurable() {
        let db = Database::open_in_memory().unwrap();
        work(&db, 0, 1);
        let mut c = cfg();
        c.streak_min_active_minutes = 61;
        let r = refresh(&db, &c, &tz(), noon(0) + 10 * H).unwrap();
        assert_eq!(r.profile.streak, 0);
        assert!(!r.profile.today_counts);
        let r = refresh(&db, &cfg(), &tz(), noon(0) + 10 * H).unwrap();
        assert_eq!(r.profile.streak, 1);
        assert!(r.streak_extended);
        assert!(r.profile.today_counts);
    }

    #[test]
    fn breaks_earn_xp_once_and_unlock_achievements() {
        let db = Database::open_in_memory().unwrap();
        let rec = |kind, outcome, secs_taken: i64| BreakRecord {
            kind,
            scheduled_at: noon(0),
            started_at: Some(noon(0)),
            ended_at: noon(0) + secs_taken * 1000,
            outcome,
            postpone_count: 0,
            planned_secs: 300,
        };
        db.insert_break(&rec(BreakKind::Short, Outcome::Completed, 300))
            .unwrap();
        db.insert_break(&rec(BreakKind::Short, Outcome::Skipped, 0))
            .unwrap();
        db.insert_break(&rec(BreakKind::Short, Outcome::FinishedEarly, 200))
            .unwrap();
        db.insert_break(&rec(BreakKind::Short, Outcome::FinishedEarly, 60))
            .unwrap();
        let r = refresh(&db, &cfg(), &tz(), noon(0)).unwrap();
        assert!(r.unlocked.iter().any(|d| d.id == "first_break"));
        let break_xp: i64 = db
            .conn()
            .query_row(
                "SELECT SUM(amount) FROM cm_xp_ledger WHERE source = 'break'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(break_xp, 10 + 5);
        refresh(&db, &cfg(), &tz(), noon(0)).unwrap();
        let again: i64 = db
            .conn()
            .query_row(
                "SELECT SUM(amount) FROM cm_xp_ledger WHERE source = 'break'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(again, break_xp);
        let views = achievement_views(&db, &cfg(), &tz(), noon(0)).unwrap();
        let b50 = views.iter().find(|v| v.id == "breaks_50").unwrap();
        assert_eq!((b50.progress, b50.unlocked), (1, false));
        assert!(
            views
                .iter()
                .find(|v| v.id == "first_break")
                .unwrap()
                .unlocked
        );
    }

    #[test]
    fn level_achievements_chain_from_other_achievements() {
        let db = Database::open_in_memory().unwrap();
        db.grant_xp("test", "seed", 970, 0).unwrap();
        // 970 + 12 active + 12 streak = 994; first_day (+10) then reaches level 5.
        work(&db, 0, 0);
        work(&db, 0, 1);
        let r = refresh(&db, &cfg(), &tz(), noon(0) + 10 * H).unwrap();
        assert!(
            r.unlocked.iter().any(|d| d.id == "level_5"),
            "{:?}",
            r.unlocked
        );
        assert!(r.profile.level.level >= 5);
    }

    #[test]
    fn hooks_and_user_rules_unlock_achievements() {
        let db = Database::open_in_memory().unwrap();
        crate::gamification::mark_milestone(&db, MILESTONE_CALENDAR_IMPORT).unwrap();
        db.conn()
            .execute(
                "INSERT INTO category_rules (category_id, rule_type, pattern, priority, is_active, created_at)
                 VALUES (1, 'app', 'myeditor', 100, 1, 0)",
                [],
            )
            .unwrap();
        let r = refresh(&db, &cfg(), &tz(), noon(0)).unwrap();
        let ids: Vec<_> = r.unlocked.iter().map(|d| d.id).collect();
        assert!(
            ids.contains(&"first_calendar") && ids.contains(&"first_rule"),
            "{ids:?}"
        );
    }

    #[test]
    fn perfect_day_needs_four_completed_breaks_and_no_others() {
        let db = Database::open_in_memory().unwrap();
        let add = |n: i64, outcome| {
            db.insert_break(&BreakRecord {
                kind: BreakKind::Micro,
                scheduled_at: noon(0) + n * H,
                started_at: None,
                ended_at: noon(0) + n * H,
                outcome,
                postpone_count: 0,
                planned_secs: 20,
            })
            .unwrap();
        };
        for n in 0..4 {
            add(n, Outcome::Completed);
        }
        assert_eq!(db.perfect_break_days(&tz(), 4).unwrap(), 1);
        add(5, Outcome::Skipped);
        assert_eq!(db.perfect_break_days(&tz(), 4).unwrap(), 0);
    }
}
