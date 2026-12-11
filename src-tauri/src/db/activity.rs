//! Reading activity back: stored `app_events` / `afk_sessions` plus the
//! span the recorder holds in memory and has not written yet.
//!
//! The recorder writes a segment when it ends, and a long one at least every
//! `flush_interval_secs` (5 minutes by default). An away period is written
//! when the user comes back. Without the [`LiveSnapshot`] the last minutes
//! of activity, and an away period that is still going on, would be missing
//! from every view.

use super::schema::Label;
use super::Database;
use rusqlite::{params, Connection};
use serde::Serialize;
use std::collections::HashMap;

/// The segment the recorder is recording right now (privacy filters
/// already applied, classified with the current rules).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OpenSegment {
    pub started_at: i64,
    /// Time of the latest sample; the segment is known to last until here.
    pub last_seen_at: i64,
    pub app: String,
    pub exe_path: Option<String>,
    pub window_title: Option<String>,
    pub url: Option<String>,
    pub domain: Option<String>,
    pub category_id: Option<i64>,
    pub productivity_score: f64,
}

/// What the recorder has in memory and not yet in the database.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct LiveSnapshot {
    pub open: Option<OpenSegment>,
    /// Start of the away period in progress.
    pub away_since: Option<i64>,
    /// Time of the latest sample.
    pub taken_at: i64,
    pub paused: bool,
}

/// One activity row, from the database or the open segment, clipped to
/// the requested window.
#[derive(Debug, Clone, PartialEq)]
pub struct EventRow {
    /// `None` for the open (not yet written) segment.
    pub id: Option<i64>,
    pub started_at: i64,
    pub ended_at: i64,
    pub app: String,
    pub exe_path: Option<String>,
    pub window_title: Option<String>,
    pub url: Option<String>,
    pub domain: Option<String>,
    pub category_id: Option<i64>,
}

impl EventRow {
    pub fn duration(&self) -> i64 {
        self.ended_at - self.started_at
    }
}

/// Name, color and label of a category.
#[derive(Debug, Clone, PartialEq)]
pub struct CategoryInfo {
    pub name: String,
    pub color: String,
    pub label: Label,
}

pub const UNCATEGORIZED_NAME: &str = "Uncategorized";
pub const UNCATEGORIZED_COLOR: &str = "#6B7280";

pub fn category_map(conn: &Connection) -> rusqlite::Result<HashMap<i64, CategoryInfo>> {
    let mut stmt = conn.prepare("SELECT id, name, color, productivity_bucket FROM categories")?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            CategoryInfo {
                name: r.get(1)?,
                color: r.get(2)?,
                label: Label::from_db(&r.get::<_, String>(3)?),
            },
        ))
    })?;
    rows.collect()
}

/// Spelling of a label in the data commands' output.
pub fn label_name(label: Option<Label>) -> &'static str {
    match label {
        Some(l) => l.as_db(),
        None => "uncategorized",
    }
}

fn clip(start: i64, end: i64, lo: i64, hi: i64) -> Option<(i64, i64)> {
    let s = start.max(lo);
    let e = end.min(hi);
    (e > s).then_some((s, e))
}

/// Stored activity overlapping `[start, end)`, clipped, oldest first.
pub fn stored_events(conn: &Connection, start: i64, end: i64) -> rusqlite::Result<Vec<EventRow>> {
    let mut stmt = conn.prepare(
        "SELECT id, started_at, ended_at, app, exe_path, window_title, url, domain, category_id
         FROM app_events
         WHERE is_idle = 0 AND started_at < ?2 AND ended_at > ?1
         ORDER BY started_at, id",
    )?;
    let rows = stmt.query_map(params![start, end], |r| {
        Ok(EventRow {
            id: Some(r.get(0)?),
            started_at: r.get::<_, i64>(1)?.max(start),
            ended_at: r.get::<_, i64>(2)?.min(end),
            app: r.get(3)?,
            exe_path: r.get(4)?,
            window_title: r.get(5)?,
            url: r.get(6)?,
            domain: r.get(7)?,
            category_id: r.get(8)?,
        })
    })?;
    rows.collect()
}

/// The open segment as a row clipped to `[start, end)`. Its start is moved
/// past the newest stored row, so a segment written a moment ago and still
/// present in an older snapshot is not counted twice.
pub fn open_event(
    conn: &Connection,
    live: Option<&LiveSnapshot>,
    start: i64,
    end: i64,
) -> rusqlite::Result<Option<EventRow>> {
    let Some(open) = live.and_then(|l| l.open.as_ref()) else {
        return Ok(None);
    };
    let stored_until: Option<i64> =
        conn.query_row("SELECT MAX(ended_at) FROM app_events", [], |r| r.get(0))?;
    let from = open.started_at.max(stored_until.unwrap_or(i64::MIN));
    Ok(
        clip(from, open.last_seen_at, start, end).map(|(s, e)| EventRow {
            id: None,
            started_at: s,
            ended_at: e,
            app: open.app.clone(),
            exe_path: open.exe_path.clone(),
            window_title: open.window_title.clone(),
            url: open.url.clone(),
            domain: open.domain.clone(),
            category_id: open.category_id,
        }),
    )
}

/// Stored activity plus the open segment.
pub fn events_with_live(
    conn: &Connection,
    live: Option<&LiveSnapshot>,
    start: i64,
    end: i64,
) -> rusqlite::Result<Vec<EventRow>> {
    let mut rows = stored_events(conn, start, end)?;
    if let Some(open) = open_event(conn, live, start, end)? {
        rows.push(open);
    }
    Ok(rows)
}

/// The away period in progress, clipped to `[start, end)`; it starts no
/// earlier than the end of the newest stored away row.
pub fn open_away(
    conn: &Connection,
    live: Option<&LiveSnapshot>,
    start: i64,
    end: i64,
) -> rusqlite::Result<Option<(i64, i64)>> {
    let Some(live) = live else { return Ok(None) };
    let Some(since) = live.away_since else {
        return Ok(None);
    };
    let stored_until: Option<i64> =
        conn.query_row("SELECT MAX(ended_at) FROM afk_sessions", [], |r| r.get(0))?;
    let from = since.max(stored_until.unwrap_or(i64::MIN));
    Ok(clip(from, live.taken_at, start, end))
}

/// Away periods overlapping `[start, end)` (stored and in progress),
/// clipped, oldest first.
pub fn away_spans(
    conn: &Connection,
    live: Option<&LiveSnapshot>,
    start: i64,
    end: i64,
) -> rusqlite::Result<Vec<(i64, i64)>> {
    let mut stmt = conn.prepare(
        "SELECT started_at, ended_at FROM afk_sessions
         WHERE started_at < ?2 AND ended_at > ?1 ORDER BY started_at",
    )?;
    let mut spans = stmt
        .query_map(params![start, end], |r| {
            Ok((r.get::<_, i64>(0)?.max(start), r.get::<_, i64>(1)?.min(end)))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    if let Some(span) = open_away(conn, live, start, end)? {
        spans.push(span);
    }
    Ok(spans)
}

impl Database {
    /// Stored activity plus the open segment for `[start, end)`.
    pub fn events_between(
        &self,
        live: Option<&LiveSnapshot>,
        start: i64,
        end: i64,
    ) -> rusqlite::Result<Vec<EventRow>> {
        events_with_live(&self.conn(), live, start, end)
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use super::*;
    use crate::db::events::AppEventRow;

    pub fn add(
        db: &Database,
        start: i64,
        end: i64,
        app: &str,
        domain: Option<&str>,
        cat: Option<i64>,
    ) {
        db.insert_app_event(&AppEventRow {
            started_at: start,
            ended_at: end,
            app: app.into(),
            exe_path: None,
            process_id: None,
            window_title: Some(format!("{app} window")),
            url: None,
            domain: domain.map(Into::into),
            category_id: cat,
            productivity_score: 0.5,
        })
        .unwrap();
    }

    pub fn open(start: i64, seen: i64, app: &str, cat: Option<i64>) -> LiveSnapshot {
        LiveSnapshot {
            open: Some(OpenSegment {
                started_at: start,
                last_seen_at: seen,
                app: app.into(),
                exe_path: None,
                window_title: None,
                url: None,
                domain: None,
                category_id: cat,
                productivity_score: 0.5,
            }),
            away_since: None,
            taken_at: seen,
            paused: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testing::*;
    use super::*;

    #[test]
    fn open_segment_is_included_and_clipped() {
        let db = Database::open_in_memory().unwrap();
        add(&db, 0, 60_000, "code.exe", None, Some(1));
        let live = open(60_000, 90_000, "slack.exe", Some(6));
        let rows = db.events_between(Some(&live), 0, 80_000).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].id, None);
        assert_eq!((rows[1].started_at, rows[1].ended_at), (60_000, 80_000));
        // Without the snapshot only the stored row is seen.
        assert_eq!(db.events_between(None, 0, 80_000).unwrap().len(), 1);
    }

    #[test]
    fn a_just_written_open_segment_is_not_counted_twice() {
        let db = Database::open_in_memory().unwrap();
        // The recorder flushed 60s..120s, the snapshot still says open
        // since 60s until 120s.
        add(&db, 60_000, 120_000, "code.exe", None, Some(1));
        let live = open(60_000, 120_000, "code.exe", Some(1));
        let rows = db.events_between(Some(&live), 0, 1_000_000).unwrap();
        let total: i64 = rows.iter().map(EventRow::duration).sum();
        assert_eq!(total, 60_000);
    }

    #[test]
    fn away_in_progress_is_a_span() {
        let db = Database::open_in_memory().unwrap();
        db.insert_afk_session(0, 10_000).unwrap();
        let live = LiveSnapshot {
            open: None,
            away_since: Some(50_000),
            taken_at: 200_000,
            paused: false,
        };
        let spans = away_spans(&db.conn(), Some(&live), 0, 150_000).unwrap();
        assert_eq!(spans, vec![(0, 10_000), (50_000, 150_000)]);
    }
}
