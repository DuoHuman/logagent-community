//! `cm_break_history`: one row per break with its final outcome.

use super::scheduler::{BreakRecord, SavedCounters};
use super::{BreakKind, Outcome};
use crate::db::Database;
use rusqlite::params;
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HistoryRow {
    pub id: i64,
    pub kind: BreakKind,
    pub scheduled_at: i64,
    pub started_at: Option<i64>,
    pub ended_at: i64,
    pub outcome: Outcome,
    pub postpone_count: u32,
    pub planned_secs: u64,
}

/// Count of breaks per outcome in a period. `compliance` is completed /
/// (all breaks), 0..1, or `None` without breaks.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct BreakStats {
    pub total: u32,
    pub completed: u32,
    pub skipped: u32,
    pub postponed: u32,
    pub finished_early: u32,
    pub postpones: u32,
    pub compliance: Option<f64>,
    pub by_kind: Vec<KindStats>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct KindStats {
    pub kind: BreakKind,
    pub total: u32,
    pub completed: u32,
}

const COUNTERS_KEY: &str = "break_counters";

impl Database {
    /// Save the break counters (one row in `settings`, replaced each time).
    pub fn save_break_counters(&self, c: &SavedCounters) -> rusqlite::Result<()> {
        let value = serde_json::to_string(c)
            .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
        self.conn().execute(
            "INSERT OR REPLACE INTO settings (key, value, description, updated_at)
             VALUES (?1, ?2, 'Break counters saved at quit and every half minute', ?3)",
            params![COUNTERS_KEY, value, crate::time::now_ms()],
        )?;
        Ok(())
    }

    /// The last saved break counters; `None` when there are none or the
    /// row cannot be read.
    pub fn load_break_counters(&self) -> Option<SavedCounters> {
        let value: String = self
            .conn()
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                [COUNTERS_KEY],
                |r| r.get(0),
            )
            .ok()?;
        serde_json::from_str(&value).ok()
    }

    pub fn insert_break(&self, r: &BreakRecord) -> rusqlite::Result<i64> {
        let conn = self.conn();
        conn.execute(
            "INSERT INTO cm_break_history
                (kind, scheduled_at, started_at, ended_at, outcome, postpone_count, planned_secs, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                r.kind.as_str(),
                r.scheduled_at,
                r.started_at,
                r.ended_at,
                r.outcome.as_str(),
                r.postpone_count,
                r.planned_secs as i64,
                crate::time::now_ms()
            ],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// Breaks scheduled in `[start, end)`, oldest first.
    pub fn break_history(&self, start: i64, end: i64) -> rusqlite::Result<Vec<HistoryRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, kind, scheduled_at, started_at, ended_at, outcome, postpone_count, planned_secs
             FROM cm_break_history WHERE scheduled_at >= ?1 AND scheduled_at < ?2
             ORDER BY scheduled_at, id",
        )?;
        let rows = stmt.query_map(params![start, end], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, Option<i64>>(3)?,
                r.get::<_, i64>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, i64>(6)?,
                r.get::<_, i64>(7)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (id, kind, scheduled_at, started_at, ended_at, outcome, pc, planned) = row?;
            let (Some(kind), Some(outcome)) = (BreakKind::parse(&kind), Outcome::parse(&outcome))
            else {
                continue;
            };
            out.push(HistoryRow {
                id,
                kind,
                scheduled_at,
                started_at,
                ended_at,
                outcome,
                postpone_count: pc.max(0) as u32,
                planned_secs: planned.max(0) as u64,
            });
        }
        Ok(out)
    }

    pub fn break_stats(&self, start: i64, end: i64) -> rusqlite::Result<BreakStats> {
        Ok(stats_of(&self.break_history(start, end)?))
    }
}

pub fn stats_of(rows: &[HistoryRow]) -> BreakStats {
    let mut s = BreakStats::default();
    for r in rows {
        s.total += 1;
        s.postpones += r.postpone_count;
        match r.outcome {
            Outcome::Completed => s.completed += 1,
            Outcome::Skipped => s.skipped += 1,
            Outcome::Postponed => s.postponed += 1,
            Outcome::FinishedEarly => s.finished_early += 1,
        }
    }
    s.compliance = (s.total > 0).then(|| s.completed as f64 / s.total as f64);
    s.by_kind = BreakKind::ALL
        .into_iter()
        .map(|k| KindStats {
            kind: k,
            total: rows.iter().filter(|r| r.kind == k).count() as u32,
            completed: rows
                .iter()
                .filter(|r| r.kind == k && r.outcome == Outcome::Completed)
                .count() as u32,
        })
        .collect();
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(kind: BreakKind, at: i64, outcome: Outcome, pc: u32) -> BreakRecord {
        BreakRecord {
            kind,
            scheduled_at: at,
            started_at: Some(at),
            ended_at: at + 20_000,
            outcome,
            postpone_count: pc,
            planned_secs: 20,
        }
    }

    #[test]
    fn break_counters_round_trip() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.load_break_counters(), None);
        let c = SavedCounters {
            saved_at: 1_000,
            active_ms: [1, 2, 3],
        };
        db.save_break_counters(&c).unwrap();
        let c2 = SavedCounters {
            saved_at: 2_000,
            active_ms: [4, 5, 6],
        };
        db.save_break_counters(&c2).unwrap();
        assert_eq!(db.load_break_counters(), Some(c2));
    }

    #[test]
    fn history_and_stats_round_trip() {
        let db = Database::open_in_memory().unwrap();
        db.insert_break(&rec(BreakKind::Micro, 1_000, Outcome::Completed, 0))
            .unwrap();
        db.insert_break(&rec(BreakKind::Short, 2_000, Outcome::Skipped, 2))
            .unwrap();
        db.insert_break(&rec(BreakKind::Micro, 3_000, Outcome::FinishedEarly, 0))
            .unwrap();
        db.insert_break(&rec(BreakKind::Long, 9_000, Outcome::Completed, 0))
            .unwrap();
        let h = db.break_history(0, 5_000).unwrap();
        assert_eq!(h.len(), 3);
        assert_eq!(h[1].outcome, Outcome::Skipped);
        assert_eq!(h[1].postpone_count, 2);
        let s = db.break_stats(0, 5_000).unwrap();
        assert_eq!(
            (s.total, s.completed, s.skipped, s.finished_early),
            (3, 1, 1, 1)
        );
        assert_eq!(s.postpones, 2);
        assert!((s.compliance.unwrap() - 1.0 / 3.0).abs() < 1e-9);
        assert_eq!(s.by_kind[0].total, 2);
        assert_eq!(db.break_stats(100_000, 200_000).unwrap().compliance, None);
    }
}
