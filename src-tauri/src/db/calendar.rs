//! Planned calendar blocks (with simple repetition) and the combined list
//! of calendar items for a period: planned blocks plus imported ICS events.
//!
//! A repeating block keeps its local wall-clock start time on every
//! occurrence (09:00 stays 09:00 across daylight-saving changes) and its
//! length in milliseconds.

use super::activity::{category_map, UNCATEGORIZED_COLOR};
use super::category_admin::{sql, DataResult};
use super::days::{format_day, local_at, local_date, parse_day, to_local};
use super::ics::expand;
use super::Database;
use chrono::{Datelike, Duration, NaiveDate, Weekday};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

pub const RECURRENCES: [&str; 4] = ["none", "daily", "weekdays", "weekly"];

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PlannedBlock {
    pub id: i64,
    pub title: String,
    pub category_id: Option<i64>,
    pub start_at: i64,
    pub end_at: i64,
    /// `none` | `daily` | `weekdays` | `weekly`
    pub recurrence: String,
    /// Last local day (`YYYY-MM-DD`, inclusive) of a repeating block.
    pub repeat_until: Option<String>,
    pub notes: Option<String>,
}

/// Input for creating or replacing a planned block.
#[derive(Debug, Clone, Deserialize)]
pub struct PlannedBlockInput {
    pub title: String,
    pub category_id: Option<i64>,
    pub start_at: i64,
    pub end_at: i64,
    #[serde(default)]
    pub recurrence: Option<String>,
    #[serde(default)]
    pub repeat_until: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CalendarItem {
    /// `planned` | `imported`
    pub kind: String,
    /// Planned block id, or imported calendar (source) id.
    pub id: i64,
    pub title: String,
    pub start: i64,
    pub end: i64,
    pub all_day: bool,
    pub category_id: Option<i64>,
    pub color: String,
    /// Planned blocks: `none` | `daily` | `weekdays` | `weekly`;
    /// imported events: `none` or `rrule`.
    pub recurrence: String,
    pub notes: Option<String>,
    pub location: Option<String>,
    /// Name of the imported calendar.
    pub source_name: Option<String>,
}

/// Color of imported calendar items.
pub const IMPORTED_COLOR: &str = "#64748B";

fn block_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<PlannedBlock> {
    Ok(PlannedBlock {
        id: r.get(0)?,
        title: r.get(1)?,
        category_id: r.get(2)?,
        start_at: r.get(3)?,
        end_at: r.get(4)?,
        recurrence: r.get(5)?,
        repeat_until: r.get(6)?,
        notes: r.get(7)?,
    })
}

const BLOCK_COLUMNS: &str =
    "id, title, category_id, start_at, end_at, recurrence, repeat_until, notes";

fn read_block(conn: &Connection, id: i64) -> rusqlite::Result<Option<PlannedBlock>> {
    conn.query_row(
        &format!("SELECT {BLOCK_COLUMNS} FROM cm_planned_blocks WHERE id = ?1"),
        [id],
        block_from_row,
    )
    .optional()
}

/// Checked and normalized input.
struct Clean {
    title: String,
    category_id: Option<i64>,
    start_at: i64,
    end_at: i64,
    recurrence: String,
    repeat_until: Option<String>,
    notes: Option<String>,
}

fn clean(conn: &Connection, input: &PlannedBlockInput) -> DataResult<Clean> {
    let title = input.title.trim().to_string();
    if title.is_empty() {
        return Err("title is empty".into());
    }
    if input.end_at <= input.start_at {
        return Err("end must be after start".into());
    }
    let recurrence = input
        .recurrence
        .as_deref()
        .unwrap_or("none")
        .trim()
        .to_ascii_lowercase();
    if !RECURRENCES.contains(&recurrence.as_str()) {
        return Err(format!(
            "unknown recurrence '{recurrence}', expected one of {}",
            RECURRENCES.join(", ")
        ));
    }
    if recurrence != "none" && input.end_at - input.start_at > 86_400_000 {
        return Err("a repeating block cannot be longer than a day".into());
    }
    let repeat_until = match input.repeat_until.as_deref().map(str::trim) {
        Some("") | None => None,
        Some(d) => Some(format_day(parse_day(d)?)),
    };
    if let Some(id) = input.category_id {
        let found: bool = conn
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM categories WHERE id = ?1)",
                [id],
                |r| r.get(0),
            )
            .map_err(sql)?;
        if !found {
            return Err(format!("category {id} does not exist"));
        }
    }
    Ok(Clean {
        title,
        category_id: input.category_id,
        start_at: input.start_at,
        end_at: input.end_at,
        recurrence,
        repeat_until,
        notes: input
            .notes
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(str::to_string),
    })
}

fn occurs_on(recurrence: &str, first: NaiveDate, date: NaiveDate) -> bool {
    match recurrence {
        "daily" => true,
        "weekdays" => !matches!(date.weekday(), Weekday::Sat | Weekday::Sun),
        "weekly" => date.weekday() == first.weekday(),
        _ => date == first,
    }
}

/// Occurrences `(start, end)` of a planned block overlapping `[from, to)`.
pub fn block_occurrences(block: &PlannedBlock, from: i64, to: i64) -> Vec<(i64, i64)> {
    let len = block.end_at - block.start_at;
    if len <= 0 || to <= from {
        return Vec::new();
    }
    if block.recurrence == "none" {
        return if block.start_at < to && block.end_at > from {
            vec![(block.start_at, block.end_at)]
        } else {
            Vec::new()
        };
    }
    let first_local = to_local(block.start_at);
    let first = first_local.date_naive();
    let time = first_local.time();
    let until = block
        .repeat_until
        .as_deref()
        .and_then(|d| parse_day(d).ok());
    let mut date = first.max(local_date(from - len) - Duration::days(1));
    let last = local_date(to);
    let mut out = Vec::new();
    while date <= last {
        if until.is_some_and(|u| date > u) {
            break;
        }
        if occurs_on(&block.recurrence, first, date) {
            let s = local_at(date, time);
            let e = s + len;
            if s < to && e > from {
                out.push((s, e));
            }
        }
        date += Duration::days(1);
    }
    out
}

impl Database {
    pub fn create_planned_block(&self, input: &PlannedBlockInput) -> DataResult<PlannedBlock> {
        let conn = self.conn();
        let c = clean(&conn, input)?;
        let now = crate::time::now_ms();
        conn.execute(
            "INSERT INTO cm_planned_blocks
                (title, category_id, start_at, end_at, recurrence, repeat_until, notes,
                 created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
            params![
                c.title,
                c.category_id,
                c.start_at,
                c.end_at,
                c.recurrence,
                c.repeat_until,
                c.notes,
                now
            ],
        )
        .map_err(sql)?;
        let id = conn.last_insert_rowid();
        read_block(&conn, id)
            .map_err(sql)?
            .ok_or_else(|| "block vanished".into())
    }

    /// Replace every field of a planned block.
    pub fn update_planned_block(
        &self,
        id: i64,
        input: &PlannedBlockInput,
    ) -> DataResult<PlannedBlock> {
        let conn = self.conn();
        let c = clean(&conn, input)?;
        let n = conn
            .execute(
                "UPDATE cm_planned_blocks
                 SET title = ?2, category_id = ?3, start_at = ?4, end_at = ?5, recurrence = ?6,
                     repeat_until = ?7, notes = ?8, updated_at = ?9
                 WHERE id = ?1",
                params![
                    id,
                    c.title,
                    c.category_id,
                    c.start_at,
                    c.end_at,
                    c.recurrence,
                    c.repeat_until,
                    c.notes,
                    crate::time::now_ms()
                ],
            )
            .map_err(sql)?;
        if n == 0 {
            return Err(format!("planned block {id} does not exist"));
        }
        read_block(&conn, id)
            .map_err(sql)?
            .ok_or_else(|| "block vanished".into())
    }

    pub fn delete_planned_block(&self, id: i64) -> DataResult<()> {
        self.conn()
            .execute("DELETE FROM cm_planned_blocks WHERE id = ?1", [id])
            .map_err(sql)?;
        Ok(())
    }

    /// Every planned block as stored (repeating ones once), by start.
    pub fn list_planned_blocks(&self) -> DataResult<Vec<PlannedBlock>> {
        let conn = self.conn();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {BLOCK_COLUMNS} FROM cm_planned_blocks ORDER BY start_at, id"
            ))
            .map_err(sql)?;
        let rows = stmt.query_map([], block_from_row).map_err(sql)?;
        rows.collect::<rusqlite::Result<_>>().map_err(sql)
    }

    /// Planned blocks (repetitions expanded) and imported events with an
    /// occurrence overlapping `[start, end)`, by start time.
    pub fn get_calendar_items(&self, start: i64, end: i64) -> DataResult<Vec<CalendarItem>> {
        if end <= start {
            return Ok(Vec::new());
        }
        let (blocks, cats) = {
            let conn = self.conn();
            let mut stmt = conn
                .prepare(&format!(
                    "SELECT {BLOCK_COLUMNS} FROM cm_planned_blocks
                     WHERE start_at < ?2 AND (recurrence <> 'none' OR end_at > ?1)"
                ))
                .map_err(sql)?;
            let blocks: Vec<PlannedBlock> = stmt
                .query_map(params![start, end], block_from_row)
                .map_err(sql)?
                .collect::<rusqlite::Result<_>>()
                .map_err(sql)?;
            let cats = category_map(&conn).map_err(sql)?;
            drop(stmt);
            (blocks, cats)
        };
        let source_names: std::collections::HashMap<i64, Option<String>> = self
            .list_ics_sources()?
            .into_iter()
            .map(|s| (s.id, s.name))
            .collect();

        let mut out = Vec::new();
        for b in &blocks {
            let color = b
                .category_id
                .and_then(|id| cats.get(&id))
                .map(|c| c.color.clone())
                .unwrap_or_else(|| UNCATEGORIZED_COLOR.to_string());
            for (s, e) in block_occurrences(b, start, end) {
                out.push(CalendarItem {
                    kind: "planned".into(),
                    id: b.id,
                    title: b.title.clone(),
                    start: s,
                    end: e,
                    all_day: false,
                    category_id: b.category_id,
                    color: color.clone(),
                    recurrence: b.recurrence.clone(),
                    notes: b.notes.clone(),
                    location: None,
                    source_name: None,
                });
            }
        }
        for (source_id, ev) in self.ics_events_near(start, end)? {
            for (s, e) in expand(&ev, start, end) {
                out.push(CalendarItem {
                    kind: "imported".into(),
                    id: source_id,
                    title: ev.summary.clone(),
                    start: s,
                    end: e,
                    all_day: ev.all_day,
                    category_id: None,
                    color: IMPORTED_COLOR.to_string(),
                    recurrence: if ev.rrule.is_some() { "rrule" } else { "none" }.into(),
                    notes: ev.description.clone(),
                    location: ev.location.clone(),
                    source_name: source_names.get(&source_id).cloned().flatten(),
                });
            }
        }
        out.sort_by(|a, b| {
            a.start
                .cmp(&b.start)
                .then_with(|| b.all_day.cmp(&a.all_day))
                .then_with(|| a.title.cmp(&b.title))
        });
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::days::{day_range, HOUR_MS};
    use chrono::NaiveTime;

    fn at(day: &str, h: u32, m: u32) -> i64 {
        local_at(
            parse_day(day).unwrap(),
            NaiveTime::from_hms_opt(h, m, 0).unwrap(),
        )
    }

    fn input(title: &str, start: i64, end: i64, rec: &str) -> PlannedBlockInput {
        PlannedBlockInput {
            title: title.into(),
            category_id: Some(1),
            start_at: start,
            end_at: end,
            recurrence: Some(rec.into()),
            repeat_until: None,
            notes: Some("  ".into()),
        }
    }

    #[test]
    fn crud_and_validation() {
        let db = Database::open_in_memory().unwrap();
        let b = db
            .create_planned_block(&input(
                "Write",
                at("2026-12-10", 9, 0),
                at("2026-12-10", 11, 0),
                "none",
            ))
            .unwrap();
        assert_eq!(b.notes, None);
        assert_eq!(b.recurrence, "none");
        let mut changed = input("Write docs", b.start_at, b.end_at, "weekly");
        changed.repeat_until = Some("2027-01-31".into());
        let b2 = db.update_planned_block(b.id, &changed).unwrap();
        assert_eq!(b2.title, "Write docs");
        assert_eq!(b2.repeat_until.as_deref(), Some("2027-01-31"));
        assert_eq!(db.list_planned_blocks().unwrap().len(), 1);
        db.delete_planned_block(b.id).unwrap();
        assert!(db.list_planned_blocks().unwrap().is_empty());

        assert!(db.create_planned_block(&input("", 0, 10, "none")).is_err());
        assert!(db
            .create_planned_block(&input("x", 10, 10, "none"))
            .is_err());
        assert!(db
            .create_planned_block(&input("x", 0, 10, "monthly"))
            .is_err());
        assert!(db
            .create_planned_block(&input("x", 0, 2 * 86_400_000, "daily"))
            .is_err());
        let mut bad_cat = input("x", 0, 10, "none");
        bad_cat.category_id = Some(999);
        assert!(db.create_planned_block(&bad_cat).is_err());
        assert!(db
            .update_planned_block(12345, &input("x", 0, 10, "none"))
            .is_err());
    }

    fn block(start: i64, end: i64, rec: &str, until: Option<&str>) -> PlannedBlock {
        PlannedBlock {
            id: 1,
            title: "b".into(),
            category_id: None,
            start_at: start,
            end_at: end,
            recurrence: rec.into(),
            repeat_until: until.map(Into::into),
            notes: None,
        }
    }

    #[test]
    fn recurrence_expansion() {
        // Thursday 2026-12-10 09:00-10:00
        let (s, e) = (at("2026-12-10", 9, 0), at("2026-12-10", 10, 0));
        let from = day_range(parse_day("2026-12-07").unwrap()).0; // Monday
        let to = day_range(parse_day("2026-12-20").unwrap()).0; // Sunday 00:00

        let daily = block_occurrences(&block(s, e, "daily", None), from, to);
        assert_eq!(daily.len(), 10); // Thu 10 .. Sat 19
        assert_eq!(daily[0], (s, e));
        assert_eq!(daily[1].0, at("2026-12-11", 9, 0));

        let weekdays = block_occurrences(&block(s, e, "weekdays", None), from, to);
        let days: Vec<u32> = weekdays.iter().map(|o| to_local(o.0).day()).collect();
        assert_eq!(days, vec![10, 11, 14, 15, 16, 17, 18]);

        let weekly = block_occurrences(&block(s, e, "weekly", None), from, to);
        assert_eq!(
            weekly,
            vec![(s, e), (at("2026-12-17", 9, 0), at("2026-12-17", 10, 0))]
        );

        let until = block_occurrences(&block(s, e, "daily", Some("2026-12-12")), from, to);
        assert_eq!(until.len(), 3);

        let none = block_occurrences(&block(s, e, "none", None), from, to);
        assert_eq!(none, vec![(s, e)]);
        // Nothing before the first occurrence.
        assert!(block_occurrences(&block(s, e, "daily", None), from, s).is_empty());
    }

    #[test]
    fn an_overnight_block_from_the_day_before_is_included() {
        let s = at("2026-12-09", 23, 0);
        let b = block(s, s + 2 * HOUR_MS, "daily", None);
        let (from, to) = day_range(parse_day("2026-12-12").unwrap());
        let occ = block_occurrences(&b, from, to);
        assert_eq!(occ.len(), 2);
        assert_eq!(occ[0].0, at("2026-12-11", 23, 0));
        assert_eq!(occ[1].0, at("2026-12-12", 23, 0));
    }

    #[test]
    fn calendar_items_combine_planned_and_imported() {
        let db = Database::open_in_memory().unwrap();
        db.create_planned_block(&input(
            "Focus",
            at("2026-12-10", 9, 0),
            at("2026-12-10", 10, 0),
            "weekdays",
        ))
        .unwrap();
        db.import_ics_text(
            "work.ics",
            "BEGIN:VCALENDAR\nX-WR-CALNAME:Team\nBEGIN:VEVENT\nDTSTART;VALUE=DATE:20261211\nSUMMARY:Offsite\nEND:VEVENT\nEND:VCALENDAR\n",
        )
        .unwrap();
        let (from, to) = day_range(parse_day("2026-12-11").unwrap());
        let items = db.get_calendar_items(from, to).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].kind, "imported");
        assert!(items[0].all_day);
        assert_eq!(items[0].source_name.as_deref(), Some("Team"));
        assert_eq!(items[1].kind, "planned");
        assert_eq!(items[1].color, "#10B981");
        assert_eq!(items[1].start, at("2026-12-11", 9, 0));
    }
}
