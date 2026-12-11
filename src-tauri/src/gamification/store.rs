//! Database side of gamification: per-day active time, the XP ledger,
//! unlocked achievements and milestones.

use super::{source, xp};
use crate::db::categories::USER_RULE_PRIORITY;
use crate::db::Database;
use chrono::{NaiveDate, TimeZone};
use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use std::collections::HashMap;

/// Milestone reported by the calendar import.
pub const MILESTONE_CALENDAR_IMPORT: &str = "calendar_import";
const MILESTONE_PREFIX: &str = "cm_milestone.";
const DAY_FORMAT: &str = "%Y-%m-%d";

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct XpEntry {
    pub source: String,
    #[serde(rename = "ref")]
    pub reference: String,
    pub amount: i64,
    pub at: i64,
}

/// Start of a local day in Unix milliseconds.
pub fn day_start<Tz: TimeZone>(tz: &Tz, day: NaiveDate) -> i64 {
    let midnight = day.and_hms_opt(0, 0, 0).expect("midnight exists");
    // A time-zone change at midnight can skip it; take the first valid hour.
    (0..3)
        .find_map(|h| {
            tz.from_local_datetime(&(midnight + chrono::Duration::hours(h)))
                .earliest()
        })
        .map(|t| t.timestamp_millis())
        .unwrap_or_else(|| midnight.and_utc().timestamp_millis())
}

pub fn local_date<Tz: TimeZone>(tz: &Tz, ms: i64) -> NaiveDate {
    tz.timestamp_millis_opt(ms)
        .earliest()
        .map(|t| t.date_naive())
        .unwrap_or_default()
}

fn parse_day(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s, DAY_FORMAT).ok()
}

impl Database {
    /// Active milliseconds recorded inside `[start, end)`.
    fn active_ms_between(&self, start: i64, end: i64) -> rusqlite::Result<i64> {
        self.conn().query_row(
            "SELECT COALESCE(SUM(MIN(ended_at, ?2) - MAX(started_at, ?1)), 0)
             FROM app_events WHERE started_at < ?2 AND ended_at > ?1",
            params![start, end],
            |r| r.get(0),
        )
    }

    /// Recompute `cm_active_days` from the last stored day (minus one, for
    /// a day that was still in progress) up to today; on the first run from
    /// the first recorded day.
    pub fn refresh_active_days<Tz: TimeZone>(&self, tz: &Tz, now: i64) -> rusqlite::Result<()> {
        let first: Option<i64> =
            self.conn()
                .query_row("SELECT MIN(started_at) FROM app_events", [], |r| r.get(0))?;
        let Some(first) = first else {
            return Ok(());
        };
        let last: Option<String> =
            self.conn()
                .query_row("SELECT MAX(day) FROM cm_active_days", [], |r| r.get(0))?;
        let today = local_date(tz, now);
        let mut day = match last.as_deref().and_then(parse_day) {
            Some(d) => d.pred_opt().unwrap_or(d),
            None => local_date(tz, first),
        };
        while day <= today {
            let next = day.succ_opt().expect("date in range");
            let ms = self.active_ms_between(day_start(tz, day), day_start(tz, next))?;
            self.conn().execute(
                "INSERT INTO cm_active_days (day, active_ms, updated_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT(day) DO UPDATE SET active_ms = excluded.active_ms, updated_at = excluded.updated_at",
                params![day.format(DAY_FORMAT).to_string(), ms, now],
            )?;
            day = next;
        }
        Ok(())
    }

    /// Every stored day with its active time, oldest first.
    pub fn active_days(&self) -> rusqlite::Result<Vec<(NaiveDate, i64)>> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT day, active_ms FROM cm_active_days ORDER BY day")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
        let mut out = Vec::new();
        for row in rows {
            let (day, ms) = row?;
            if let Some(d) = parse_day(&day) {
                out.push((d, ms));
            }
        }
        Ok(out)
    }

    /// Insert or correct one grant. Returns true when a row changed.
    pub fn grant_xp(
        &self,
        source: &str,
        reference: &str,
        amount: i64,
        at: i64,
    ) -> rusqlite::Result<bool> {
        let n = self.conn().execute(
            "INSERT INTO cm_xp_ledger (source, ref, amount, at, created_at) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(source, ref) DO UPDATE SET amount = excluded.amount
             WHERE cm_xp_ledger.amount <> excluded.amount",
            params![source, reference, amount, at, crate::time::now_ms()],
        )?;
        Ok(n > 0)
    }

    /// Grant XP for every completed break (and for breaks finished early
    /// after at least half of their time, at half the amount) that has no
    /// grant yet.
    pub fn grant_break_xp(&self) -> rusqlite::Result<usize> {
        use crate::breaks::BreakKind::{Long, Micro, Short};
        self.conn().execute(
            "INSERT OR IGNORE INTO cm_xp_ledger (source, ref, amount, at, created_at)
             SELECT ?1, CAST(id AS TEXT), amount, ended_at, ?5 FROM (
                SELECT id, ended_at,
                    (CASE kind WHEN 'micro' THEN ?2 WHEN 'short' THEN ?3 ELSE ?4 END)
                    / (CASE outcome WHEN 'completed' THEN 1 ELSE 2 END) AS amount
                FROM cm_break_history
                WHERE outcome = 'completed'
                   OR (outcome = 'finished_early' AND started_at IS NOT NULL
                       AND (ended_at - started_at) * 2 >= planned_secs * 1000)
             ) WHERE amount > 0",
            params![
                source::BREAK,
                xp::break_completed(Micro),
                xp::break_completed(Short),
                xp::break_completed(Long),
                crate::time::now_ms()
            ],
        )
    }

    pub fn total_xp(&self) -> rusqlite::Result<i64> {
        self.conn().query_row(
            "SELECT COALESCE(SUM(amount), 0) FROM cm_xp_ledger",
            [],
            |r| r.get(0),
        )
    }

    /// Grants dated in `[start, end)`, oldest first.
    pub fn xp_history(&self, start: i64, end: i64) -> rusqlite::Result<Vec<XpEntry>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT source, ref, amount, at FROM cm_xp_ledger
             WHERE at >= ?1 AND at < ?2 AND amount <> 0 ORDER BY at, id",
        )?;
        let rows = stmt.query_map(params![start, end], |r| {
            Ok(XpEntry {
                source: r.get(0)?,
                reference: r.get(1)?,
                amount: r.get(2)?,
                at: r.get(3)?,
            })
        })?;
        rows.collect()
    }

    pub fn unlocked_achievements(&self) -> rusqlite::Result<HashMap<String, i64>> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT id, unlocked_at FROM cm_achievements")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
        rows.collect()
    }

    /// Returns true when it was not unlocked before.
    pub fn unlock_achievement(&self, id: &str, at: i64) -> rusqlite::Result<bool> {
        let n = self.conn().execute(
            "INSERT OR IGNORE INTO cm_achievements (id, unlocked_at) VALUES (?1, ?2)",
            params![id, at],
        )?;
        Ok(n > 0)
    }

    /// Completed breaks per kind: (micro, short, long).
    pub fn completed_breaks(&self) -> rusqlite::Result<(i64, i64, i64)> {
        self.conn().query_row(
            "SELECT COALESCE(SUM(kind = 'micro'), 0), COALESCE(SUM(kind = 'short'), 0),
                    COALESCE(SUM(kind = 'long'), 0)
             FROM cm_break_history WHERE outcome = 'completed'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
    }

    /// Local days with at least `min_breaks` breaks, all completed.
    pub fn perfect_break_days<Tz: TimeZone>(
        &self,
        tz: &Tz,
        min_breaks: usize,
    ) -> rusqlite::Result<i64> {
        let conn = self.conn();
        let mut stmt =
            conn.prepare("SELECT scheduled_at, outcome = 'completed' FROM cm_break_history")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, bool>(1)?)))?;
        let mut days: HashMap<NaiveDate, (usize, bool)> = HashMap::new();
        for row in rows {
            let (at, completed) = row?;
            let e = days.entry(local_date(tz, at)).or_insert((0, true));
            e.0 += 1;
            e.1 &= completed;
        }
        Ok(days
            .values()
            .filter(|(n, all)| *n >= min_breaks && *all)
            .count() as i64)
    }

    pub fn user_category_rules(&self) -> rusqlite::Result<i64> {
        self.conn().query_row(
            "SELECT COUNT(*) FROM category_rules WHERE priority >= ?1",
            params![USER_RULE_PRIORITY],
            |r| r.get(0),
        )
    }

    pub fn milestone_reached(&self, name: &str) -> rusqlite::Result<bool> {
        Ok(self
            .conn()
            .query_row(
                "SELECT 1 FROM settings WHERE key = ?1",
                params![format!("{MILESTONE_PREFIX}{name}")],
                |r| r.get::<_, i64>(0),
            )
            .optional()?
            .is_some())
    }
}

/// Record that a milestone happened (kept once, with its first time).
pub fn mark_milestone(db: &Database, name: &str) -> rusqlite::Result<()> {
    let now = crate::time::now_ms();
    db.conn().execute(
        "INSERT OR IGNORE INTO settings (key, value, description, updated_at) VALUES (?1, ?2, ?3, ?2)",
        params![
            format!("{MILESTONE_PREFIX}{name}"),
            now.to_string(),
            "First time this happened (achievements)"
        ],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;

    #[test]
    fn day_bounds_follow_the_local_offset() {
        let tz = FixedOffset::east_opt(3 * 3600).unwrap();
        let d = NaiveDate::from_ymd_opt(2026, 1, 2).unwrap();
        let start = day_start(&tz, d);
        assert_eq!(start, 1_767_301_200_000); // 2026-01-01T21:00:00Z
        assert_eq!(local_date(&tz, start), d);
        assert_eq!(local_date(&tz, start - 1), d.pred_opt().unwrap());
    }

    #[test]
    fn grants_are_idempotent_and_correctable() {
        let db = Database::open_in_memory().unwrap();
        assert!(db.grant_xp("active", "2026-01-01", 10, 0).unwrap());
        assert!(!db.grant_xp("active", "2026-01-01", 10, 0).unwrap());
        assert!(db.grant_xp("active", "2026-01-01", 12, 0).unwrap());
        assert_eq!(db.total_xp().unwrap(), 12);
        mark_milestone(&db, MILESTONE_CALENDAR_IMPORT).unwrap();
        mark_milestone(&db, MILESTONE_CALENDAR_IMPORT).unwrap();
        assert!(db.milestone_reached(MILESTONE_CALENDAR_IMPORT).unwrap());
        assert!(!db.milestone_reached("other").unwrap());
    }
}
