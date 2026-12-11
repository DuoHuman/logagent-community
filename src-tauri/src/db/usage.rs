//! `get_basic_usage`: time per application, domain and category, active time
//! and away time for a period. A plain `GROUP BY`; every row is clipped to
//! the requested `[start, end)` window so a segment that crosses midnight is
//! split correctly between days.

use super::Database;
use rusqlite::params;
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AppUsage {
    pub app: String,
    pub duration_ms: i64,
    /// The category with the most time for this application in the period
    /// (`None` when that time matched no rule).
    pub category_id: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DomainUsage {
    pub domain: String,
    pub duration_ms: i64,
    /// The category with the most time on this site in the period.
    pub category_id: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CategoryUsage {
    /// `None` for activity that matched no rule.
    pub category_id: Option<i64>,
    pub name: String,
    pub color: String,
    pub duration_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BasicUsage {
    pub start: i64,
    pub end: i64,
    pub active_ms: i64,
    pub afk_ms: i64,
    pub by_app: Vec<AppUsage>,
    pub by_domain: Vec<DomainUsage>,
    pub by_category: Vec<CategoryUsage>,
}

/// SQL expression: the part of a row's `[started_at, ended_at)` inside
/// `[?1, ?2)`.
const CLIPPED: &str = "(MIN(ended_at, ?2) - MAX(started_at, ?1))";
const OVERLAPS: &str = "started_at < ?2 AND ended_at > ?1";

/// Sum `(key, category, ms)` rows per key: total time, and the category
/// with the most time (ties: the lower id, `None` last). Longest first,
/// then by key.
pub fn ranked(rows: Vec<(String, Option<i64>, i64)>) -> Vec<(String, i64, Option<i64>)> {
    use std::collections::HashMap;
    let mut acc: HashMap<String, (i64, HashMap<Option<i64>, i64>)> = HashMap::new();
    for (key, cat, ms) in rows {
        let e = acc.entry(key).or_default();
        e.0 += ms;
        *e.1.entry(cat).or_default() += ms;
    }
    let mut out: Vec<(String, i64, Option<i64>)> = acc
        .into_iter()
        .map(|(key, (total, cats))| (key, total, dominant(&cats)))
        .collect();
    out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    out
}

/// The category with the most time; ties go to the lower id, `None` last.
pub fn dominant(cats: &std::collections::HashMap<Option<i64>, i64>) -> Option<i64> {
    cats.iter()
        .max_by(|a, b| {
            a.1.cmp(b.1).then_with(|| match (a.0, b.0) {
                (Some(x), Some(y)) => y.cmp(x),
                (Some(_), None) => std::cmp::Ordering::Greater,
                (None, Some(_)) => std::cmp::Ordering::Less,
                (None, None) => std::cmp::Ordering::Equal,
            })
        })
        .and_then(|(c, _)| *c)
}

impl Database {
    pub fn get_basic_usage(&self, start: i64, end: i64) -> rusqlite::Result<BasicUsage> {
        let mut usage = BasicUsage {
            start,
            end,
            active_ms: 0,
            afk_ms: 0,
            by_app: Vec::new(),
            by_domain: Vec::new(),
            by_category: Vec::new(),
        };
        if end <= start {
            return Ok(usage);
        }
        let conn = self.conn();

        usage.active_ms = conn.query_row(
            &format!("SELECT COALESCE(SUM({CLIPPED}), 0) FROM app_events WHERE is_idle = 0 AND {OVERLAPS}"),
            params![start, end],
            |r| r.get(0),
        )?;
        usage.afk_ms = conn.query_row(
            &format!("SELECT COALESCE(SUM({CLIPPED}), 0) FROM afk_sessions WHERE {OVERLAPS}"),
            params![start, end],
            |r| r.get(0),
        )?;

        let mut stmt = conn.prepare(&format!(
            "SELECT app, category_id, SUM({CLIPPED}) FROM app_events
             WHERE is_idle = 0 AND {OVERLAPS}
             GROUP BY app, category_id"
        ))?;
        let rows = stmt
            .query_map(params![start, end], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })?
            .collect::<rusqlite::Result<Vec<(String, Option<i64>, i64)>>>()?;
        usage.by_app = ranked(rows)
            .into_iter()
            .map(|(app, duration_ms, category_id)| AppUsage {
                app,
                duration_ms,
                category_id,
            })
            .collect();

        let mut stmt = conn.prepare(&format!(
            "SELECT domain, category_id, SUM({CLIPPED}) FROM app_events
             WHERE is_idle = 0 AND domain IS NOT NULL AND domain <> '' AND {OVERLAPS}
             GROUP BY domain, category_id"
        ))?;
        let rows = stmt
            .query_map(params![start, end], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })?
            .collect::<rusqlite::Result<Vec<(String, Option<i64>, i64)>>>()?;
        usage.by_domain = ranked(rows)
            .into_iter()
            .map(|(domain, duration_ms, category_id)| DomainUsage {
                domain,
                duration_ms,
                category_id,
            })
            .collect();

        let mut stmt = conn.prepare(
            "SELECT e.category_id, COALESCE(c.name, 'Uncategorized'), COALESCE(c.color, '#6B7280'),
                    SUM(MIN(e.ended_at, ?2) - MAX(e.started_at, ?1)) AS ms
             FROM app_events e LEFT JOIN categories c ON c.id = e.category_id
             WHERE e.is_idle = 0 AND e.started_at < ?2 AND e.ended_at > ?1
             GROUP BY e.category_id ORDER BY ms DESC",
        )?;
        usage.by_category = stmt
            .query_map(params![start, end], |r| {
                Ok(CategoryUsage {
                    category_id: r.get(0)?,
                    name: r.get(1)?,
                    color: r.get(2)?,
                    duration_ms: r.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;

        Ok(usage)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::events::AppEventRow;

    fn row(start: i64, end: i64, app: &str, domain: Option<&str>, cat: Option<i64>) -> AppEventRow {
        AppEventRow {
            started_at: start,
            ended_at: end,
            app: app.into(),
            exe_path: None,
            process_id: None,
            window_title: None,
            url: None,
            domain: domain.map(Into::into),
            category_id: cat,
            productivity_score: 0.5,
        }
    }

    #[test]
    fn sums_by_app_domain_category_and_afk() {
        let db = Database::open_in_memory().unwrap();
        db.insert_app_event(&row(1_000, 61_000, "code.exe", None, Some(1)))
            .unwrap();
        db.insert_app_event(&row(
            61_000,
            91_000,
            "chrome.exe",
            Some("youtube.com"),
            Some(9),
        ))
        .unwrap();
        db.insert_app_event(&row(
            91_000,
            101_000,
            "chrome.exe",
            Some("github.com"),
            Some(1),
        ))
        .unwrap();
        db.insert_app_event(&row(101_000, 106_000, "mystery.exe", None, None))
            .unwrap();
        db.insert_afk_session(106_000, 306_000).unwrap();

        let u = db.get_basic_usage(0, 1_000_000).unwrap();
        assert_eq!(u.active_ms, 60_000 + 30_000 + 10_000 + 5_000);
        assert_eq!(u.afk_ms, 200_000);
        assert_eq!(
            u.by_app,
            vec![
                AppUsage {
                    app: "code.exe".into(),
                    duration_ms: 60_000,
                    category_id: Some(1),
                },
                AppUsage {
                    app: "chrome.exe".into(),
                    duration_ms: 40_000,
                    category_id: Some(9),
                },
                AppUsage {
                    app: "mystery.exe".into(),
                    duration_ms: 5_000,
                    category_id: None,
                },
            ]
        );
        assert_eq!(
            u.by_domain,
            vec![
                DomainUsage {
                    domain: "youtube.com".into(),
                    duration_ms: 30_000,
                    category_id: Some(9),
                },
                DomainUsage {
                    domain: "github.com".into(),
                    duration_ms: 10_000,
                    category_id: Some(1),
                },
            ]
        );
        assert_eq!(u.by_category[0].category_id, Some(1));
        assert_eq!(u.by_category[0].name, "Development");
        assert_eq!(u.by_category[0].duration_ms, 70_000);
        let unc = u
            .by_category
            .iter()
            .find(|c| c.category_id.is_none())
            .unwrap();
        assert_eq!(unc.name, "Uncategorized");
        assert_eq!(unc.duration_ms, 5_000);
    }

    #[test]
    fn rows_crossing_the_window_are_clipped() {
        let db = Database::open_in_memory().unwrap();
        // 23:50 -> 00:10 around a "midnight" at 100_000
        db.insert_app_event(&row(90_000, 110_000, "code.exe", None, Some(1)))
            .unwrap();
        db.insert_afk_session(95_000, 120_000).unwrap();
        let day1 = db.get_basic_usage(0, 100_000).unwrap();
        let day2 = db.get_basic_usage(100_000, 200_000).unwrap();
        assert_eq!(day1.active_ms, 10_000);
        assert_eq!(day2.active_ms, 10_000);
        assert_eq!(day1.afk_ms, 5_000);
        assert_eq!(day2.afk_ms, 20_000);
        assert_eq!(day1.by_app[0].duration_ms, 10_000);
    }

    #[test]
    fn empty_or_inverted_window_returns_zeroes() {
        let db = Database::open_in_memory().unwrap();
        db.insert_app_event(&row(0, 10, "a", None, None)).unwrap();
        let u = db.get_basic_usage(100, 50).unwrap();
        assert_eq!(u.active_ms, 0);
        assert!(u.by_app.is_empty());
        let u = db.get_basic_usage(500, 600).unwrap();
        assert_eq!(u.active_ms, 0);
        assert!(u.by_category.is_empty());
    }
}
