//! `get_timeline`: the activity of a period as merged sessions, away spans
//! and an hour-by-hour histogram by category, including what the recorder
//! has not written yet.

use super::activity::{
    away_spans, category_map, events_with_live, label_name, open_away, CategoryInfo, EventRow,
    LiveSnapshot, UNCATEGORIZED_COLOR, UNCATEGORIZED_NAME,
};
use super::category_admin::{sql, DataResult};
use super::days::hour_boundaries;
use super::Database;
use serde::Serialize;
use std::collections::HashMap;

/// Default: consecutive segments of the same application and site are one
/// session when less than this lies between them.
pub const DEFAULT_MERGE_GAP_SECS: i64 = 60;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TimelineSession {
    pub start: i64,
    pub end: i64,
    pub app: String,
    pub domain: Option<String>,
    /// Title of the longest segment in the session (if titles are recorded).
    pub title: Option<String>,
    pub category_id: Option<i64>,
    pub category_name: String,
    pub color: String,
    /// `productive` | `neutral` | `distractive` | `uncategorized`
    pub label: String,
    /// Recorded time inside the session (gaps excluded).
    pub active_ms: i64,
    pub segment_count: i64,
    /// Contains the segment that is still being recorded.
    pub live: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AwaySpan {
    pub start: i64,
    pub end: i64,
    /// The away period is still going on.
    pub ongoing: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HourCategory {
    pub category_id: Option<i64>,
    pub ms: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HourBucket {
    /// Start of the local hour (Unix ms).
    pub start: i64,
    pub active_ms: i64,
    /// Longest first.
    pub by_category: Vec<HourCategory>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LegendEntry {
    pub category_id: Option<i64>,
    pub name: String,
    pub color: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Timeline {
    pub start: i64,
    pub end: i64,
    pub merge_gap_ms: i64,
    pub sessions: Vec<TimelineSession>,
    pub away: Vec<AwaySpan>,
    pub hours: Vec<HourBucket>,
    /// Every category that appears in `sessions` / `hours`.
    pub legend: Vec<LegendEntry>,
}

fn legend_entry(cats: &HashMap<i64, CategoryInfo>, id: Option<i64>) -> LegendEntry {
    match id.and_then(|i| cats.get(&i)) {
        Some(c) => LegendEntry {
            category_id: id,
            name: c.name.clone(),
            color: c.color.clone(),
            label: label_name(Some(c.label)).to_string(),
        },
        None => LegendEntry {
            category_id: None,
            name: UNCATEGORIZED_NAME.to_string(),
            color: UNCATEGORIZED_COLOR.to_string(),
            label: label_name(None).to_string(),
        },
    }
}

/// Merge consecutive segments of the same application and site when the
/// gap between them is shorter than `gap_ms` and no away period lies in
/// the gap. `events` must be sorted by start.
pub fn merge_sessions(
    events: &[EventRow],
    away: &[(i64, i64)],
    gap_ms: i64,
    cats: &HashMap<i64, CategoryInfo>,
) -> Vec<TimelineSession> {
    struct Building {
        start: i64,
        end: i64,
        app: String,
        domain: Option<String>,
        titles: HashMap<Option<String>, i64>,
        cats: HashMap<Option<i64>, i64>,
        active_ms: i64,
        count: i64,
        live: bool,
    }
    fn finish(b: Building, cats: &HashMap<i64, CategoryInfo>) -> TimelineSession {
        let title = b
            .titles
            .into_iter()
            .max_by(|x, y| x.1.cmp(&y.1).then_with(|| y.0.cmp(&x.0)))
            .and_then(|(t, _)| t);
        let category_id = b
            .cats
            .into_iter()
            .max_by(|x, y| x.1.cmp(&y.1).then_with(|| y.0.cmp(&x.0)))
            .and_then(|(c, _)| c);
        let legend = legend_entry(cats, category_id);
        TimelineSession {
            start: b.start,
            end: b.end,
            app: b.app,
            domain: b.domain,
            title,
            category_id: legend.category_id,
            category_name: legend.name,
            color: legend.color,
            label: legend.label,
            active_ms: b.active_ms,
            segment_count: b.count,
            live: b.live,
        }
    }
    let away_in = |from: i64, to: i64| away.iter().any(|&(s, e)| s < to.max(from + 1) && e > from);

    let mut out = Vec::new();
    let mut cur: Option<Building> = None;
    for ev in events {
        let dur = ev.duration();
        if dur <= 0 {
            continue;
        }
        if let Some(b) = cur.as_mut() {
            let same = b.app == ev.app && b.domain == ev.domain;
            let gap = ev.started_at - b.end;
            if same && gap < gap_ms && !away_in(b.end, ev.started_at) {
                b.end = b.end.max(ev.ended_at);
                *b.titles.entry(ev.window_title.clone()).or_default() += dur;
                *b.cats.entry(ev.category_id).or_default() += dur;
                b.active_ms += dur;
                b.count += 1;
                b.live |= ev.id.is_none();
                continue;
            }
        }
        if let Some(done) = cur.take() {
            out.push(finish(done, cats));
        }
        cur = Some(Building {
            start: ev.started_at,
            end: ev.ended_at,
            app: ev.app.clone(),
            domain: ev.domain.clone(),
            titles: HashMap::from([(ev.window_title.clone(), dur)]),
            cats: HashMap::from([(ev.category_id, dur)]),
            active_ms: dur,
            count: 1,
            live: ev.id.is_none(),
        });
    }
    if let Some(done) = cur.take() {
        out.push(finish(done, cats));
    }
    out
}

/// Split activity over hour boundaries (`bounds` from
/// [`hour_boundaries`]).
pub fn hour_histogram(events: &[EventRow], bounds: &[i64]) -> Vec<HourBucket> {
    if bounds.len() < 2 {
        return Vec::new();
    }
    let mut per_hour: Vec<HashMap<Option<i64>, i64>> = vec![HashMap::new(); bounds.len() - 1];
    for ev in events {
        // First hour whose end is after the event start.
        let mut i = bounds
            .partition_point(|&b| b <= ev.started_at)
            .saturating_sub(1);
        while i + 1 < bounds.len() && bounds[i] < ev.ended_at {
            let s = ev.started_at.max(bounds[i]);
            let e = ev.ended_at.min(bounds[i + 1]);
            if e > s {
                *per_hour[i].entry(ev.category_id).or_default() += e - s;
            }
            i += 1;
        }
    }
    per_hour
        .into_iter()
        .enumerate()
        .map(|(i, map)| {
            let mut by_category: Vec<HourCategory> = map
                .into_iter()
                .map(|(category_id, ms)| HourCategory { category_id, ms })
                .collect();
            by_category.sort_by(|a, b| {
                b.ms.cmp(&a.ms)
                    .then_with(|| a.category_id.cmp(&b.category_id))
            });
            HourBucket {
                start: bounds[i],
                active_ms: by_category.iter().map(|c| c.ms).sum(),
                by_category,
            }
        })
        .collect()
}

impl Database {
    /// Sessions, away spans and the hourly histogram for `[start, end)`.
    /// `merge_gap_secs` defaults to [`DEFAULT_MERGE_GAP_SECS`].
    pub fn get_timeline(
        &self,
        live: Option<&LiveSnapshot>,
        start: i64,
        end: i64,
        merge_gap_secs: Option<i64>,
    ) -> DataResult<Timeline> {
        let gap_ms = merge_gap_secs.unwrap_or(DEFAULT_MERGE_GAP_SECS).max(0) * 1000;
        let mut timeline = Timeline {
            start,
            end,
            merge_gap_ms: gap_ms,
            sessions: Vec::new(),
            away: Vec::new(),
            hours: Vec::new(),
            legend: Vec::new(),
        };
        if end <= start {
            return Ok(timeline);
        }
        let conn = self.conn();
        let cats = category_map(&conn).map_err(sql)?;
        let mut events = events_with_live(&conn, live, start, end).map_err(sql)?;
        events.sort_by_key(|e| (e.started_at, e.ended_at));
        let away = away_spans(&conn, live, start, end).map_err(sql)?;
        let ongoing = open_away(&conn, live, start, end).map_err(sql)?;

        timeline.sessions = merge_sessions(&events, &away, gap_ms, &cats);
        timeline.away = away
            .iter()
            .map(|&(s, e)| AwaySpan {
                start: s,
                end: e,
                ongoing: ongoing == Some((s, e)),
            })
            .collect();
        timeline.hours = hour_histogram(&events, &hour_boundaries(start, end));
        let mut ids: Vec<Option<i64>> = events.iter().map(|e| e.category_id).collect();
        ids.sort();
        ids.dedup();
        timeline.legend = ids.into_iter().map(|id| legend_entry(&cats, id)).collect();
        Ok(timeline)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::activity::testing::{add, open};
    use crate::db::days::{day_range, parse_day, HOUR_MS};

    #[test]
    fn merges_same_app_across_short_gaps_only() {
        let db = Database::open_in_memory().unwrap();
        // code 0-10s, code 20-30s (gap 10s), chrome 30-40, code 40-50,
        // code 200-210 (gap 150s)
        add(&db, 0, 10_000, "code.exe", None, Some(1));
        add(&db, 20_000, 30_000, "code.exe", None, Some(1));
        add(
            &db,
            30_000,
            40_000,
            "chrome.exe",
            Some("github.com"),
            Some(1),
        );
        add(&db, 40_000, 50_000, "code.exe", None, Some(1));
        add(&db, 200_000, 210_000, "code.exe", None, Some(1));
        let t = db.get_timeline(None, 0, 1_000_000, Some(60)).unwrap();
        let s: Vec<(&str, i64, i64, i64)> = t
            .sessions
            .iter()
            .map(|s| (s.app.as_str(), s.start, s.end, s.active_ms))
            .collect();
        assert_eq!(
            s,
            vec![
                ("code.exe", 0, 30_000, 20_000),
                ("chrome.exe", 30_000, 40_000, 10_000),
                ("code.exe", 40_000, 50_000, 10_000),
                ("code.exe", 200_000, 210_000, 10_000),
            ]
        );
        assert_eq!(t.sessions[0].segment_count, 2);
        assert_eq!(t.sessions[0].category_name, "Development");
        assert_eq!(t.sessions[0].label, "productive");
        // A bigger gap setting joins the last two code sessions.
        let t = db.get_timeline(None, 0, 1_000_000, Some(200)).unwrap();
        assert_eq!(t.sessions.len(), 3);
    }

    #[test]
    fn same_domain_in_different_browsers_is_not_merged_and_away_breaks_sessions() {
        let db = Database::open_in_memory().unwrap();
        add(&db, 0, 10_000, "chrome.exe", Some("a.com"), None);
        add(&db, 10_000, 20_000, "chrome.exe", Some("b.com"), None);
        add(&db, 30_000, 40_000, "chrome.exe", Some("b.com"), None);
        db.insert_afk_session(20_000, 25_000).unwrap();
        let t = db.get_timeline(None, 0, 100_000, None).unwrap();
        assert_eq!(t.sessions.len(), 3);
        assert_eq!(
            t.away,
            vec![AwaySpan {
                start: 20_000,
                end: 25_000,
                ongoing: false
            }]
        );
        assert_eq!(t.legend.len(), 1);
        assert_eq!(t.legend[0].name, "Uncategorized");
    }

    #[test]
    fn open_segment_and_ongoing_away_are_visible() {
        let db = Database::open_in_memory().unwrap();
        add(&db, 0, 10_000, "code.exe", None, Some(1));
        let live = open(10_000, 50_000, "code.exe", Some(1));
        let t = db.get_timeline(Some(&live), 0, 100_000, None).unwrap();
        assert_eq!(t.sessions.len(), 1);
        assert_eq!(t.sessions[0].end, 50_000);
        assert_eq!(t.sessions[0].active_ms, 50_000);
        assert!(t.sessions[0].live);

        let away = LiveSnapshot {
            open: None,
            away_since: Some(10_000),
            taken_at: 70_000,
            paused: false,
        };
        let t = db.get_timeline(Some(&away), 0, 100_000, None).unwrap();
        assert_eq!(
            t.away,
            vec![AwaySpan {
                start: 10_000,
                end: 70_000,
                ongoing: true
            }]
        );
    }

    #[test]
    fn hourly_histogram_splits_at_local_hours() {
        let db = Database::open_in_memory().unwrap();
        let (day, _) = day_range(parse_day("2026-02-10").unwrap());
        // 00:50-01:20 Development, 01:30-01:40 uncategorized
        add(
            &db,
            day + 50 * 60_000,
            day + 80 * 60_000,
            "code.exe",
            None,
            Some(1),
        );
        add(
            &db,
            day + 90 * 60_000,
            day + 100 * 60_000,
            "x.exe",
            None,
            None,
        );
        let t = db.get_timeline(None, day, day + 3 * HOUR_MS, None).unwrap();
        assert_eq!(t.hours.len(), 3);
        assert_eq!(t.hours[0].start, day);
        assert_eq!(t.hours[0].active_ms, 10 * 60_000);
        assert_eq!(t.hours[1].active_ms, 30 * 60_000);
        assert_eq!(
            t.hours[1].by_category,
            vec![
                HourCategory {
                    category_id: Some(1),
                    ms: 20 * 60_000
                },
                HourCategory {
                    category_id: None,
                    ms: 10 * 60_000
                },
            ]
        );
        assert_eq!(t.hours[2].active_ms, 0);
    }
}
