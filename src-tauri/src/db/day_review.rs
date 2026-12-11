//! Day review, day notes, the widget state and per-day / per-week usage,
//! all including what the recorder has not written yet. Days and weeks are
//! local (see [`super::days`]).

use super::activity::{
    away_spans, category_map, events_with_live, label_name, open_away, open_event, EventRow,
    LiveSnapshot, UNCATEGORIZED_COLOR, UNCATEGORIZED_NAME,
};
use super::calendar::CalendarItem;
use super::category_admin::{sql, DataResult};
use super::days::{day_range, format_day, parse_day, today, week_start};
use super::schema::Label;
use super::usage::{AppUsage, BasicUsage, CategoryUsage, DomainUsage};
use super::Database;
use chrono::Duration;
use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use std::collections::HashMap;

/// How many applications / categories the day review lists.
pub const TOP_N: usize = 10;

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct LabelSplit {
    pub productive_ms: i64,
    pub neutral_ms: i64,
    pub distractive_ms: i64,
    pub uncategorized_ms: i64,
}

impl LabelSplit {
    fn add(&mut self, label: Option<Label>, ms: i64) {
        match label {
            Some(Label::Productive) => self.productive_ms += ms,
            Some(Label::Neutral) => self.neutral_ms += ms,
            Some(Label::Distracting) => self.distractive_ms += ms,
            None => self.uncategorized_ms += ms,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ReviewCategory {
    pub category_id: Option<i64>,
    pub name: String,
    pub color: String,
    pub label: String,
    pub duration_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DayNote {
    pub date: String,
    pub note: String,
    /// Set when the day was closed.
    pub closed_at: Option<i64>,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DayReview {
    pub date: String,
    pub start: i64,
    pub end: i64,
    pub active_ms: i64,
    pub afk_ms: i64,
    pub first_activity: Option<i64>,
    pub last_activity: Option<i64>,
    pub top_apps: Vec<AppUsage>,
    pub top_categories: Vec<ReviewCategory>,
    pub split: LabelSplit,
    pub calendar: Vec<CalendarItem>,
    pub note: Option<DayNote>,
    /// Breaks of that day by outcome (from the break history).
    pub breaks: Option<crate::breaks::store::BreakStats>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WidgetState {
    pub now: i64,
    /// Active time today (local day).
    pub active_ms_today: i64,
    /// Current continuous active stretch; 0 when away or paused.
    pub stretch_ms: i64,
    pub stretch_since: Option<i64>,
    pub paused: bool,
    pub away: bool,
    pub current_app: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct UsagePoint {
    /// First local day of the period (`YYYY-MM-DD`).
    pub period: String,
    pub start: i64,
    pub end: i64,
    pub active_ms: i64,
    pub afk_ms: i64,
    #[serde(flatten)]
    pub split: LabelSplit,
}

fn sum(events: &[EventRow]) -> i64 {
    events.iter().map(EventRow::duration).sum()
}

fn spans_sum(spans: &[(i64, i64)]) -> i64 {
    spans.iter().map(|(s, e)| e - s).sum()
}

/// Continuous active stretch ending at `now`: walk back over activity while
/// the gaps are shorter than `max_gap_ms` and no away period lies in them.
pub fn stretch_start(
    events: &[EventRow],
    away: &[(i64, i64)],
    now: i64,
    max_gap_ms: i64,
) -> Option<i64> {
    let mut sorted: Vec<&EventRow> = events.iter().filter(|e| e.duration() > 0).collect();
    sorted.sort_by_key(|e| std::cmp::Reverse(e.ended_at));
    let mut cursor = now;
    let mut since = None;
    for ev in sorted {
        if ev.ended_at < cursor {
            let gap_has_away = away.iter().any(|&(s, e)| s < cursor && e > ev.ended_at);
            if cursor - ev.ended_at > max_gap_ms || gap_has_away {
                break;
            }
        }
        since = Some(ev.started_at.min(since.unwrap_or(i64::MAX)));
        cursor = cursor.min(ev.started_at);
    }
    since
}

impl Database {
    /// `get_basic_usage` plus the open segment and the away period in
    /// progress.
    pub fn get_basic_usage_live(
        &self,
        live: Option<&LiveSnapshot>,
        start: i64,
        end: i64,
    ) -> rusqlite::Result<BasicUsage> {
        let mut usage = self.get_basic_usage(start, end)?;
        if end <= start {
            return Ok(usage);
        }
        let conn = self.conn();
        if let Some((s, e)) = open_away(&conn, live, start, end)? {
            usage.afk_ms += e - s;
        }
        let Some(ev) = open_event(&conn, live, start, end)? else {
            return Ok(usage);
        };
        let ms = ev.duration();
        usage.active_ms += ms;
        match usage.by_app.iter_mut().find(|a| a.app == ev.app) {
            Some(a) => a.duration_ms += ms,
            None => usage.by_app.push(AppUsage {
                app: ev.app.clone(),
                duration_ms: ms,
                category_id: ev.category_id,
            }),
        }
        usage.by_app.sort_by(|a, b| {
            b.duration_ms
                .cmp(&a.duration_ms)
                .then_with(|| a.app.cmp(&b.app))
        });
        if let Some(domain) = ev.domain.as_deref().filter(|d| !d.is_empty()) {
            match usage.by_domain.iter_mut().find(|d| d.domain == domain) {
                Some(d) => d.duration_ms += ms,
                None => usage.by_domain.push(DomainUsage {
                    domain: domain.to_string(),
                    duration_ms: ms,
                    category_id: ev.category_id,
                }),
            }
            usage.by_domain.sort_by(|a, b| {
                b.duration_ms
                    .cmp(&a.duration_ms)
                    .then_with(|| a.domain.cmp(&b.domain))
            });
        }
        match usage
            .by_category
            .iter_mut()
            .find(|c| c.category_id == ev.category_id)
        {
            Some(c) => c.duration_ms += ms,
            None => {
                let cats = category_map(&conn)?;
                let info = ev.category_id.and_then(|id| cats.get(&id));
                usage.by_category.push(CategoryUsage {
                    category_id: ev.category_id,
                    name: info
                        .map(|c| c.name.clone())
                        .unwrap_or_else(|| UNCATEGORIZED_NAME.into()),
                    color: info
                        .map(|c| c.color.clone())
                        .unwrap_or_else(|| UNCATEGORIZED_COLOR.into()),
                    duration_ms: ms,
                })
            }
        }
        usage
            .by_category
            .sort_by(|a, b| b.duration_ms.cmp(&a.duration_ms));
        Ok(usage)
    }

    /// Everything about one local day (`YYYY-MM-DD`).
    pub fn get_day_review(&self, live: Option<&LiveSnapshot>, date: &str) -> DataResult<DayReview> {
        let day = parse_day(date)?;
        let (start, end) = day_range(day);
        let (events, away, cats) = {
            let conn = self.conn();
            (
                events_with_live(&conn, live, start, end).map_err(sql)?,
                away_spans(&conn, live, start, end).map_err(sql)?,
                category_map(&conn).map_err(sql)?,
            )
        };

        let mut by_app: HashMap<&str, (i64, HashMap<Option<i64>, i64>)> = HashMap::new();
        let mut by_cat: HashMap<Option<i64>, i64> = HashMap::new();
        let mut split = LabelSplit::default();
        for ev in &events {
            let ms = ev.duration();
            let a = by_app.entry(ev.app.as_str()).or_default();
            a.0 += ms;
            *a.1.entry(ev.category_id).or_default() += ms;
            *by_cat.entry(ev.category_id).or_default() += ms;
            split.add(
                ev.category_id.and_then(|id| cats.get(&id)).map(|c| c.label),
                ms,
            );
        }
        let mut top_apps: Vec<AppUsage> = by_app
            .into_iter()
            .map(|(app, (ms, cats))| AppUsage {
                app: app.to_string(),
                duration_ms: ms,
                category_id: super::usage::dominant(&cats),
            })
            .collect();
        top_apps.sort_by(|a, b| {
            b.duration_ms
                .cmp(&a.duration_ms)
                .then_with(|| a.app.cmp(&b.app))
        });
        top_apps.truncate(TOP_N);
        let mut top_categories: Vec<ReviewCategory> = by_cat
            .into_iter()
            .map(|(id, ms)| {
                let info = id.and_then(|i| cats.get(&i));
                ReviewCategory {
                    category_id: id,
                    name: info
                        .map(|c| c.name.clone())
                        .unwrap_or_else(|| UNCATEGORIZED_NAME.into()),
                    color: info
                        .map(|c| c.color.clone())
                        .unwrap_or_else(|| UNCATEGORIZED_COLOR.into()),
                    label: label_name(info.map(|c| c.label)).to_string(),
                    duration_ms: ms,
                }
            })
            .collect();
        top_categories.sort_by(|a, b| {
            b.duration_ms
                .cmp(&a.duration_ms)
                .then_with(|| a.name.cmp(&b.name))
        });
        top_categories.truncate(TOP_N);

        Ok(DayReview {
            date: format_day(day),
            start,
            end,
            active_ms: sum(&events),
            afk_ms: spans_sum(&away),
            first_activity: events.iter().map(|e| e.started_at).min(),
            last_activity: events.iter().map(|e| e.ended_at).max(),
            top_apps,
            top_categories,
            split,
            calendar: self.get_calendar_items(start, end)?,
            note: self.get_day_note(date)?,
            breaks: Some(self.break_stats(start, end).map_err(|e| e.to_string())?),
        })
    }

    /// Close a day with a note (closing again replaces the note).
    pub fn close_day(&self, date: &str, note: &str) -> DataResult<DayNote> {
        let day = format_day(parse_day(date)?);
        let now = crate::time::now_ms();
        self.conn()
            .execute(
                "INSERT INTO cm_day_notes (day, note, closed_at, updated_at)
                 VALUES (?1, ?2, ?3, ?3)
                 ON CONFLICT(day) DO UPDATE SET note = excluded.note,
                     closed_at = excluded.closed_at, updated_at = excluded.updated_at",
                params![day, note.trim(), now],
            )
            .map_err(sql)?;
        self.get_day_note(&day)?
            .ok_or_else(|| "day note vanished".into())
    }

    pub fn get_day_note(&self, date: &str) -> DataResult<Option<DayNote>> {
        let day = format_day(parse_day(date)?);
        self.conn()
            .query_row(
                "SELECT day, note, closed_at, updated_at FROM cm_day_notes WHERE day = ?1",
                [day],
                |r| {
                    Ok(DayNote {
                        date: r.get(0)?,
                        note: r.get(1)?,
                        closed_at: r.get(2)?,
                        updated_at: r.get(3)?,
                    })
                },
            )
            .optional()
            .map_err(sql)
    }

    /// State for the small always-on widget. `max_gap_ms` is the longest
    /// pause between segments that still counts as one stretch (the away
    /// threshold is a good value).
    pub fn get_widget_state(
        &self,
        live: Option<&LiveSnapshot>,
        max_gap_ms: i64,
    ) -> DataResult<WidgetState> {
        let now = live
            .map(|l| l.taken_at)
            .filter(|t| *t > 0)
            .unwrap_or_else(crate::time::now_ms);
        let paused = live.is_some_and(|l| l.paused);
        let away = live.is_some_and(|l| l.away_since.is_some());
        let (today_start, _) = day_range(today());
        let conn = self.conn();
        let today_events =
            events_with_live(&conn, live, today_start, now.max(today_start)).map_err(sql)?;
        let mut state = WidgetState {
            now,
            active_ms_today: sum(&today_events),
            stretch_ms: 0,
            stretch_since: None,
            paused,
            away,
            current_app: live.and_then(|l| l.open.as_ref()).map(|o| o.app.clone()),
        };
        if paused || away {
            return Ok(state);
        }
        let from = now - 24 * 3_600_000;
        let events = events_with_live(&conn, live, from, now).map_err(sql)?;
        let away_list = away_spans(&conn, live, from, now).map_err(sql)?;
        if let Some(since) = stretch_start(&events, &away_list, now, max_gap_ms) {
            state.stretch_since = Some(since);
            state.stretch_ms = now - since;
        }
        Ok(state)
    }

    /// Active / away time and the label split per local day or week
    /// (`group` = `day` | `week`, weeks start on Monday) for the local days
    /// `start_date ..= end_date`.
    pub fn get_usage_series(
        &self,
        live: Option<&LiveSnapshot>,
        start_date: &str,
        end_date: &str,
        group: &str,
    ) -> DataResult<Vec<UsagePoint>> {
        let first = parse_day(start_date)?;
        let last = parse_day(end_date)?;
        if last < first {
            return Ok(Vec::new());
        }
        if (last - first).num_days() > 3 * 366 {
            return Err("range is longer than three years".into());
        }
        // Period starts (local dates), plus the day after the last one.
        let mut starts = Vec::new();
        match group {
            "day" => {
                let mut d = first;
                while d <= last {
                    starts.push(d);
                    d += Duration::days(1);
                }
            }
            "week" => {
                let mut d = week_start(first);
                while d <= last {
                    starts.push(d);
                    d += Duration::weeks(1);
                }
            }
            other => return Err(format!("unknown group '{other}', expected day or week")),
        }
        let bounds: Vec<i64> = starts
            .iter()
            .map(|d| day_range(*d).0)
            .chain(std::iter::once(match group {
                "week" => day_range(*starts.last().expect("non-empty") + Duration::weeks(1)).0,
                _ => day_range(last).1,
            }))
            .collect();
        let (lo, hi) = (bounds[0], *bounds.last().expect("non-empty"));
        let conn = self.conn();
        let cats = category_map(&conn).map_err(sql)?;
        let events = events_with_live(&conn, live, lo, hi).map_err(sql)?;
        let away = away_spans(&conn, live, lo, hi).map_err(sql)?;
        drop(conn);

        let mut points: Vec<UsagePoint> = starts
            .iter()
            .enumerate()
            .map(|(i, d)| UsagePoint {
                period: format_day(*d),
                start: bounds[i],
                end: bounds[i + 1],
                active_ms: 0,
                afk_ms: 0,
                split: LabelSplit::default(),
            })
            .collect();
        let mut spread = |s: i64, e: i64, f: &mut dyn FnMut(&mut UsagePoint, i64)| {
            let mut i = bounds.partition_point(|&b| b <= s).saturating_sub(1);
            while i < points.len() && bounds[i] < e {
                let part = e.min(bounds[i + 1]) - s.max(bounds[i]);
                if part > 0 {
                    f(&mut points[i], part);
                }
                i += 1;
            }
        };
        for ev in &events {
            let label = ev.category_id.and_then(|id| cats.get(&id)).map(|c| c.label);
            spread(ev.started_at, ev.ended_at, &mut |p, ms| {
                p.active_ms += ms;
                p.split.add(label, ms);
            });
        }
        for &(s, e) in &away {
            spread(s, e, &mut |p, ms| p.afk_ms += ms);
        }
        Ok(points)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::activity::testing::{add, open};
    use crate::db::days::{local_at, HOUR_MS};
    use chrono::NaiveTime;

    fn at(day: &str, h: u32, m: u32) -> i64 {
        local_at(
            parse_day(day).unwrap(),
            NaiveTime::from_hms_opt(h, m, 0).unwrap(),
        )
    }

    #[test]
    fn day_review_sums_the_local_day() {
        let db = Database::open_in_memory().unwrap();
        let d = "2026-12-09";
        // Crosses the previous midnight: only the part after 00:00 counts.
        add(
            &db,
            at("2026-12-08", 23, 50),
            at(d, 0, 10),
            "code.exe",
            None,
            Some(1),
        );
        add(&db, at(d, 9, 0), at(d, 10, 0), "code.exe", None, Some(1));
        add(
            &db,
            at(d, 10, 0),
            at(d, 10, 30),
            "chrome.exe",
            Some("youtube.com"),
            Some(9),
        );
        add(
            &db,
            at(d, 10, 30),
            at(d, 10, 40),
            "slack.exe",
            None,
            Some(6),
        );
        add(&db, at(d, 10, 40), at(d, 10, 45), "x.exe", None, None);
        db.insert_afk_session(at(d, 11, 0), at(d, 12, 0)).unwrap();
        db.close_day(d, " good day ").unwrap();

        let r = db.get_day_review(None, d).unwrap();
        assert_eq!(r.active_ms, (10 + 60 + 30 + 10 + 5) * 60_000);
        assert_eq!(r.afk_ms, HOUR_MS);
        assert_eq!(r.first_activity, Some(at(d, 0, 0)));
        assert_eq!(r.last_activity, Some(at(d, 10, 45)));
        assert_eq!(r.top_apps[0].app, "code.exe");
        assert_eq!(r.top_apps[0].duration_ms, 70 * 60_000);
        assert_eq!(r.top_categories[0].name, "Development");
        assert_eq!(r.top_categories[0].label, "productive");
        assert_eq!(
            r.split,
            LabelSplit {
                productive_ms: 70 * 60_000,
                neutral_ms: 10 * 60_000,
                distractive_ms: 30 * 60_000,
                uncategorized_ms: 5 * 60_000,
            }
        );
        assert_eq!(r.note.as_ref().unwrap().note, "good day");
        assert!(r.note.unwrap().closed_at.is_some());
        assert_eq!(r.breaks.as_ref().map(|b| b.total), Some(0));
        assert!(db.get_day_review(None, "yesterday").is_err());
    }

    #[test]
    fn day_notes_are_replaced() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.get_day_note("2026-12-01").unwrap(), None);
        db.close_day("2026-12-01", "a").unwrap();
        let n = db.close_day("2026-12-01", "b").unwrap();
        assert_eq!(n.note, "b");
        assert_eq!(n.date, "2026-12-01");
    }

    #[test]
    fn basic_usage_includes_the_open_segment_and_ongoing_away() {
        let db = Database::open_in_memory().unwrap();
        add(&db, 0, 60_000, "code.exe", None, Some(1));
        let live = open(60_000, 120_000, "mystery.exe", None);
        let u = db.get_basic_usage_live(Some(&live), 0, 1_000_000).unwrap();
        assert_eq!(u.active_ms, 120_000);
        assert_eq!(u.by_app.len(), 2);
        assert!(u
            .by_category
            .iter()
            .any(|c| c.category_id.is_none() && c.duration_ms == 60_000));
        let live = open(60_000, 120_000, "code.exe", Some(1));
        let u = db.get_basic_usage_live(Some(&live), 0, 1_000_000).unwrap();
        assert_eq!(
            u.by_app,
            vec![AppUsage {
                app: "code.exe".into(),
                duration_ms: 120_000,
                category_id: Some(1),
            }]
        );
        assert_eq!(u.by_category[0].duration_ms, 120_000);

        let away = LiveSnapshot {
            open: None,
            away_since: Some(60_000),
            taken_at: 300_000,
            paused: false,
        };
        let u = db.get_basic_usage_live(Some(&away), 0, 1_000_000).unwrap();
        assert_eq!(u.afk_ms, 240_000);
    }

    #[test]
    fn stretch_walks_back_over_short_gaps_only() {
        let ev = |s: i64, e: i64| EventRow {
            id: Some(1),
            started_at: s,
            ended_at: e,
            app: "a".into(),
            exe_path: None,
            window_title: None,
            url: None,
            domain: None,
            category_id: None,
        };
        let events = vec![ev(0, 100_000), ev(400_000, 500_000), ev(520_000, 600_000)];
        // Gap 500->520 is short; 100->400 is too long.
        assert_eq!(stretch_start(&events, &[], 610_000, 180_000), Some(400_000));
        // An away span inside a short gap breaks the stretch.
        assert_eq!(
            stretch_start(&events, &[(505_000, 515_000)], 610_000, 180_000),
            Some(520_000)
        );
        // Nothing recent.
        assert_eq!(stretch_start(&events, &[], 2_000_000, 180_000), None);
    }

    #[test]
    fn widget_state_includes_the_open_segment() {
        let db = Database::open_in_memory().unwrap();
        let now = crate::time::now_ms();
        add(&db, now - 600_000, now - 300_000, "code.exe", None, Some(1));
        let live = open(now - 290_000, now, "code.exe", Some(1));
        let w = db.get_widget_state(Some(&live), 180_000).unwrap();
        assert_eq!(w.stretch_since, Some(now - 600_000));
        assert_eq!(w.stretch_ms, 600_000);
        assert_eq!(w.current_app.as_deref(), Some("code.exe"));
        // Around local midnight part of this lies in yesterday.
        assert!(w.active_ms_today <= 590_000);
        let paused = LiveSnapshot {
            paused: true,
            open: None,
            ..live.clone()
        };
        let w = db.get_widget_state(Some(&paused), 180_000).unwrap();
        assert!(w.paused);
        assert_eq!(w.stretch_ms, 0);
    }

    #[test]
    fn usage_series_by_day_and_week() {
        let db = Database::open_in_memory().unwrap();
        // Mon 2026-12-07 .. Sun 2026-12-13, then Mon 2026-12-14
        add(
            &db,
            at("2026-12-07", 23, 0),
            at("2026-12-08", 1, 0),
            "code.exe",
            None,
            Some(1),
        );
        add(
            &db,
            at("2026-12-10", 9, 0),
            at("2026-12-10", 9, 30),
            "chrome.exe",
            None,
            Some(9),
        );
        add(
            &db,
            at("2026-12-14", 9, 0),
            at("2026-12-14", 10, 0),
            "x.exe",
            None,
            None,
        );
        db.insert_afk_session(at("2026-12-10", 12, 0), at("2026-12-10", 12, 15))
            .unwrap();

        let days = db
            .get_usage_series(None, "2026-12-07", "2026-12-14", "day")
            .unwrap();
        assert_eq!(days.len(), 8);
        assert_eq!(days[0].period, "2026-12-07");
        assert_eq!(days[0].active_ms, HOUR_MS);
        assert_eq!(days[1].active_ms, HOUR_MS);
        assert_eq!(days[3].split.distractive_ms, 30 * 60_000);
        assert_eq!(days[3].afk_ms, 15 * 60_000);
        assert_eq!(days[7].split.uncategorized_ms, HOUR_MS);

        let weeks = db
            .get_usage_series(None, "2026-12-09", "2026-12-14", "week")
            .unwrap();
        assert_eq!(weeks.len(), 2);
        assert_eq!(weeks[0].period, "2026-12-07");
        assert_eq!(weeks[0].active_ms, 2 * HOUR_MS + 30 * 60_000);
        assert_eq!(weeks[0].split.productive_ms, 2 * HOUR_MS);
        assert_eq!(weeks[1].period, "2026-12-14");
        assert_eq!(weeks[1].active_ms, HOUR_MS);

        assert!(db
            .get_usage_series(None, "2026-12-07", "2026-12-14", "month")
            .is_err());
        assert!(db
            .get_usage_series(None, "2026-12-14", "2026-12-07", "day")
            .unwrap()
            .is_empty());
    }
}
