//! Read-only import of iCalendar (`.ics`) files, and expansion of their
//! repeating events.
//!
//! The parser is small and handles what calendar exports commonly contain:
//! * line folding, `\,` `\;` `\n` `\\` escapes, quoted parameters;
//! * `VEVENT` with `DTSTART`, `DTEND` or `DURATION`, `SUMMARY`,
//!   `LOCATION`, `DESCRIPTION`, `UID`, `STATUS:CANCELLED` (skipped);
//! * all-day events (`VALUE=DATE`), UTC times (`...Z`) and floating times;
//! * `RRULE` with `FREQ=DAILY|WEEKLY|MONTHLY|YEARLY`, `INTERVAL`, `COUNT`,
//!   `UNTIL`, and `BYDAY` (plain weekdays) for weekly rules; `EXDATE`;
//!   `RECURRENCE-ID` overrides (the override replaces that occurrence).
//!
//! Not supported, documented:
//! * `TZID=...` times are read as local time of this computer (no time
//!   zone database is bundled); `VTIMEZONE` blocks are ignored. `TZID=UTC`
//!   (and `GMT`, `Etc/UTC`) is read as UTC.
//! * `RRULE` parts other than the above (`BYMONTHDAY`, `BYSETPOS`,
//!   `BYMONTH`, `BYDAY` with an ordinal or outside weekly rules, ...): the
//!   event shows only its first occurrence. `RDATE` is ignored.
//! * Repetition is computed in local wall-clock time.

use super::category_admin::{sql, DataResult};
use super::days::{day_start, local_at, local_date, local_ms, to_local};
use super::Database;
use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, NaiveTime, Weekday};
use rusqlite::params;
use serde::Serialize;

/// One `VEVENT` after parsing.
#[derive(Debug, Clone, PartialEq)]
pub struct IcsEvent {
    pub uid: Option<String>,
    pub summary: String,
    pub location: Option<String>,
    pub description: Option<String>,
    pub start_at: i64,
    pub end_at: i64,
    pub all_day: bool,
    pub rrule: Option<String>,
    pub exdates: Vec<i64>,
    pub recurrence_id: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct IcsCalendar {
    pub name: Option<String>,
    pub events: Vec<IcsEvent>,
}

fn unfold(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for raw in text.split('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if let Some(rest) = line.strip_prefix([' ', '\t']) {
            if let Some(last) = lines.last_mut() {
                last.push_str(rest);
                continue;
            }
        }
        if !line.is_empty() {
            lines.push(line.to_string());
        }
    }
    lines
}

/// (name, parameters, value) of one content line.
type ContentLine = (String, Vec<(String, String)>, String);

/// `NAME;P1=a;P2="b:c":value` -> (NAME, [(P1, a), (P2, b:c)], value)
fn split_line(line: &str) -> Option<ContentLine> {
    let mut in_quotes = false;
    let mut colon = None;
    for (i, ch) in line.char_indices() {
        match ch {
            '"' => in_quotes = !in_quotes,
            ':' if !in_quotes => {
                colon = Some(i);
                break;
            }
            _ => {}
        }
    }
    let colon = colon?;
    let (head, value) = (&line[..colon], &line[colon + 1..]);
    let mut parts = Vec::new();
    let mut cur = String::new();
    in_quotes = false;
    for ch in head.chars() {
        match ch {
            '"' => in_quotes = !in_quotes,
            ';' if !in_quotes => parts.push(std::mem::take(&mut cur)),
            _ => cur.push(ch),
        }
    }
    parts.push(cur);
    let name = parts.remove(0).to_ascii_uppercase();
    let params = parts
        .into_iter()
        .filter_map(|p| {
            let (k, v) = p.split_once('=')?;
            Some((k.to_ascii_uppercase(), v.to_string()))
        })
        .collect();
    Some((name, params, value.to_string()))
}

fn unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') | Some('N') => out.push('\n'),
                Some(other) => out.push(other),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn param<'a>(params: &'a [(String, String)], key: &str) -> Option<&'a str> {
    params
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
}

/// A parsed DATE or DATE-TIME: Unix ms and whether it was a date.
fn parse_when(value: &str, params: &[(String, String)]) -> Option<(i64, bool)> {
    let v = value.trim();
    let is_date = param(params, "VALUE").is_some_and(|p| p.eq_ignore_ascii_case("DATE"))
        || (v.len() == 8 && v.chars().all(|c| c.is_ascii_digit()));
    if is_date {
        let d = NaiveDate::parse_from_str(&v[..8.min(v.len())], "%Y%m%d").ok()?;
        return Some((day_start(d), true));
    }
    let (body, utc) = match v.strip_suffix(['Z', 'z']) {
        Some(b) => (b, true),
        None => (v, false),
    };
    let naive = NaiveDateTime::parse_from_str(body, "%Y%m%dT%H%M%S").ok()?;
    let tz_utc = param(params, "TZID").is_some_and(|t| {
        let t = t.trim_matches('"').to_ascii_uppercase();
        matches!(t.as_str(), "UTC" | "GMT" | "ETC/UTC" | "ETC/GMT" | "Z")
    });
    if utc || tz_utc {
        Some((naive.and_utc().timestamp_millis(), false))
    } else {
        // Floating time, or TZID read as local time (see module docs).
        Some((local_ms(naive), false))
    }
}

/// `P1W`, `PT1H30M`, `P1DT2H`, `-PT15M` -> ms.
fn parse_duration(value: &str) -> Option<i64> {
    let v = value.trim();
    let (sign, v) = match v.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, v.strip_prefix('+').unwrap_or(v)),
    };
    let v = v.strip_prefix('P')?;
    let mut total = 0i64;
    let mut num = String::new();
    let mut in_time = false;
    for c in v.chars() {
        match c {
            '0'..='9' => num.push(c),
            'T' => in_time = true,
            'W' | 'D' | 'H' | 'M' | 'S' => {
                let n: i64 = num.parse().ok()?;
                num.clear();
                total += n * match (c, in_time) {
                    ('W', _) => 7 * 86_400_000,
                    ('D', _) => 86_400_000,
                    ('H', true) => 3_600_000,
                    ('M', true) => 60_000,
                    ('S', true) => 1_000,
                    _ => return None,
                };
            }
            _ => return None,
        }
    }
    Some(sign * total)
}

/// Parse an iCalendar text. Events without `DTSTART` are dropped.
pub fn parse_ics(text: &str) -> IcsCalendar {
    let mut cal = IcsCalendar::default();
    // Component stack; properties are read only directly inside VEVENT.
    let mut stack: Vec<String> = Vec::new();
    #[derive(Default)]
    struct Draft {
        uid: Option<String>,
        summary: Option<String>,
        location: Option<String>,
        description: Option<String>,
        start: Option<(i64, bool)>,
        end: Option<(i64, bool)>,
        duration: Option<i64>,
        rrule: Option<String>,
        exdates: Vec<i64>,
        recurrence_id: Option<i64>,
        cancelled: bool,
    }
    let mut draft = Draft::default();

    for line in unfold(text) {
        let Some((name, params, value)) = split_line(&line) else {
            continue;
        };
        match name.as_str() {
            "BEGIN" => {
                let comp = value.trim().to_ascii_uppercase();
                if comp == "VEVENT" {
                    draft = Draft::default();
                }
                stack.push(comp);
                continue;
            }
            "END" => {
                let comp = value.trim().to_ascii_uppercase();
                if comp == "VEVENT" && stack.last().map(String::as_str) == Some("VEVENT") {
                    let d = std::mem::take(&mut draft);
                    if let (Some((start, all_day)), false) = (d.start, d.cancelled) {
                        let end = match (d.end, d.duration) {
                            (Some((e, _)), _) => e,
                            (None, Some(ms)) => start + ms,
                            (None, None) if all_day => {
                                day_start(local_date(start) + Duration::days(1))
                            }
                            (None, None) => start,
                        };
                        cal.events.push(IcsEvent {
                            uid: d.uid,
                            summary: d.summary.unwrap_or_default(),
                            location: d.location,
                            description: d.description,
                            start_at: start,
                            end_at: end.max(start),
                            all_day,
                            rrule: d.rrule,
                            exdates: d.exdates,
                            recurrence_id: d.recurrence_id,
                        });
                    }
                }
                stack.pop();
                continue;
            }
            _ => {}
        }
        let in_event = stack.last().map(String::as_str) == Some("VEVENT");
        if stack.len() == 1 && name == "X-WR-CALNAME" {
            cal.name = Some(unescape(&value)).filter(|n| !n.trim().is_empty());
        }
        if !in_event {
            continue;
        }
        match name.as_str() {
            "UID" => draft.uid = Some(value.trim().to_string()),
            "SUMMARY" => draft.summary = Some(unescape(&value)),
            "LOCATION" => draft.location = Some(unescape(&value)).filter(|s| !s.is_empty()),
            "DESCRIPTION" => draft.description = Some(unescape(&value)).filter(|s| !s.is_empty()),
            "DTSTART" => draft.start = parse_when(&value, &params),
            "DTEND" => draft.end = parse_when(&value, &params),
            "DURATION" => draft.duration = parse_duration(&value),
            "RRULE" => draft.rrule = Some(value.trim().to_string()),
            "EXDATE" => draft.exdates.extend(
                value
                    .split(',')
                    .filter_map(|v| parse_when(v, &params).map(|(ms, _)| ms)),
            ),
            "RECURRENCE-ID" => draft.recurrence_id = parse_when(&value, &params).map(|(ms, _)| ms),
            "STATUS" => draft.cancelled = value.trim().eq_ignore_ascii_case("CANCELLED"),
            _ => {}
        }
    }

    // An override (RECURRENCE-ID) replaces one occurrence of its series.
    let overrides: Vec<(String, i64)> = cal
        .events
        .iter()
        .filter_map(|e| Some((e.uid.clone()?, e.recurrence_id?)))
        .collect();
    for ev in cal.events.iter_mut().filter(|e| e.rrule.is_some()) {
        for (uid, at) in &overrides {
            if ev.uid.as_deref() == Some(uid.as_str()) && ev.recurrence_id.is_none() {
                ev.exdates.push(*at);
            }
        }
    }
    cal
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Freq {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

#[derive(Debug, Clone, PartialEq)]
struct Rule {
    freq: Freq,
    interval: i64,
    count: Option<i64>,
    until: Option<i64>,
    by_day: Vec<Weekday>,
}

/// `None` when the rule uses something this module does not support.
fn parse_rrule(value: &str) -> Option<Rule> {
    let mut rule = Rule {
        freq: Freq::Daily,
        interval: 1,
        count: None,
        until: None,
        by_day: Vec::new(),
    };
    let mut freq = None;
    for part in value.split(';').filter(|p| !p.is_empty()) {
        let (k, v) = part.split_once('=')?;
        match k.to_ascii_uppercase().as_str() {
            "FREQ" => {
                freq = Some(match v.to_ascii_uppercase().as_str() {
                    "DAILY" => Freq::Daily,
                    "WEEKLY" => Freq::Weekly,
                    "MONTHLY" => Freq::Monthly,
                    "YEARLY" => Freq::Yearly,
                    _ => return None,
                })
            }
            "INTERVAL" => rule.interval = v.parse().ok().filter(|n: &i64| *n >= 1)?,
            "COUNT" => rule.count = Some(v.parse().ok()?),
            "UNTIL" => {
                let (ms, is_date) = parse_when(v, &[])?;
                // A date-only UNTIL includes that whole day.
                rule.until = Some(if is_date {
                    day_start(local_date(ms) + Duration::days(1)) - 1
                } else {
                    ms
                });
            }
            "BYDAY" => {
                for d in v.split(',') {
                    rule.by_day
                        .push(match d.trim().to_ascii_uppercase().as_str() {
                            "MO" => Weekday::Mon,
                            "TU" => Weekday::Tue,
                            "WE" => Weekday::Wed,
                            "TH" => Weekday::Thu,
                            "FR" => Weekday::Fri,
                            "SA" => Weekday::Sat,
                            "SU" => Weekday::Sun,
                            _ => return None, // ordinal like 2TU
                        });
                }
            }
            "WKST" => {}
            _ => return None,
        }
    }
    rule.freq = freq?;
    if !rule.by_day.is_empty() && rule.freq != Freq::Weekly {
        return None;
    }
    Some(rule)
}

fn add_months(date: NaiveDate, months: i64) -> Option<NaiveDate> {
    let total = date.year() as i64 * 12 + date.month0() as i64 + months;
    let year = i32::try_from(total.div_euclid(12)).ok()?;
    let month = total.rem_euclid(12) as u32 + 1;
    NaiveDate::from_ymd_opt(year, month, date.day())
}

/// Upper bound on generated candidates per series.
const MAX_STEPS: i64 = 50_000;

/// Occurrences `(start, end)` of an event that overlap `[from, to)`.
pub fn expand(ev: &IcsEvent, from: i64, to: i64) -> Vec<(i64, i64)> {
    let len = ev.end_at - ev.start_at;
    let overlaps = |s: i64| s < to && s + len.max(1) > from;
    let single = || {
        if overlaps(ev.start_at) {
            vec![(ev.start_at, ev.end_at)]
        } else {
            vec![]
        }
    };
    let Some(rule) = ev.rrule.as_deref().and_then(parse_rrule) else {
        return single();
    };

    let local = to_local(ev.start_at);
    let first_date = local.date_naive();
    let time: NaiveTime = local.time();
    let day_len = if ev.all_day {
        // Length in whole days, so all-day events keep to dates across DST.
        Some((local_date(ev.end_at.max(ev.start_at + 1) - 1) - first_date).num_days() + 1)
    } else {
        None
    };
    let at = |d: NaiveDate| -> (i64, i64) {
        match day_len {
            Some(days) => (day_start(d), day_start(d + Duration::days(days))),
            None => {
                let s = local_at(d, time);
                (s, s + len)
            }
        }
    };

    // Candidate dates in order, starting at DTSTART.
    let mut dates: Vec<NaiveDate> = Vec::new();
    let mut produced = 0i64;
    let mut out = Vec::new();
    let week0 = first_date - Duration::days(first_date.weekday().num_days_from_monday() as i64);
    let mut by_day = rule.by_day.clone();
    by_day.sort_by_key(|d| d.num_days_from_monday());
    // Without COUNT nothing before the range matters: jump close to it
    // (conservatively, a step or more early).
    let first_step = if rule.count.is_none() {
        let days = (local_date(from - len.max(0)) - first_date).num_days();
        let per_step = rule.interval
            * match rule.freq {
                Freq::Daily => 1,
                Freq::Weekly => 7,
                Freq::Monthly => 31,
                Freq::Yearly => 366,
            };
        (days / per_step - 1).max(0)
    } else {
        0
    };
    'outer: for step in first_step..first_step + MAX_STEPS {
        dates.clear();
        match rule.freq {
            Freq::Daily => dates.push(first_date + Duration::days(step * rule.interval)),
            Freq::Weekly if by_day.is_empty() => {
                dates.push(first_date + Duration::weeks(step * rule.interval))
            }
            Freq::Weekly => {
                let week = week0 + Duration::weeks(step * rule.interval);
                for d in &by_day {
                    let date = week + Duration::days(d.num_days_from_monday() as i64);
                    if date >= first_date {
                        dates.push(date);
                    }
                }
            }
            Freq::Monthly => {
                if let Some(d) = add_months(first_date, step * rule.interval) {
                    dates.push(d);
                }
            }
            Freq::Yearly => {
                if let Some(d) = add_months(first_date, 12 * step * rule.interval) {
                    dates.push(d);
                }
            }
        }
        for &date in &dates {
            let (s, e) = at(date);
            if rule.count.is_some_and(|c| produced >= c)
                || rule.until.is_some_and(|u| s > u)
                || s >= to
            {
                break 'outer;
            }
            produced += 1;
            if !ev.exdates.contains(&s) && overlaps(s) {
                out.push((s, e));
            }
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct IcsSource {
    pub id: i64,
    pub location: String,
    pub name: Option<String>,
    pub imported_at: Option<i64>,
    pub event_count: i64,
    pub last_error: Option<String>,
}

/// `webcal://` is plain HTTPS.
fn http_url(location: &str) -> Option<String> {
    let lower = location.to_ascii_lowercase();
    if lower.starts_with("webcal://") {
        Some(format!("https://{}", &location["webcal://".len()..]))
    } else if lower.starts_with("http://") || lower.starts_with("https://") {
        Some(location.to_string())
    } else {
        None
    }
}

/// Largest calendar file accepted (bytes).
const MAX_ICS_BYTES: u64 = 20 * 1024 * 1024;

fn fetch(location: &str) -> DataResult<String> {
    if let Some(url) = http_url(location) {
        let tls = native_tls::TlsConnector::new().map_err(|e| e.to_string())?;
        let agent = ureq::AgentBuilder::new()
            .tls_connector(std::sync::Arc::new(tls))
            .timeout(std::time::Duration::from_secs(30))
            .build();
        let resp = agent.get(&url).call().map_err(|e| e.to_string())?;
        let mut body = String::new();
        use std::io::Read;
        resp.into_reader()
            .take(MAX_ICS_BYTES)
            .read_to_string(&mut body)
            .map_err(|e| e.to_string())?;
        Ok(body)
    } else {
        let path = std::path::Path::new(location.trim());
        let meta = std::fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
        if meta.len() > MAX_ICS_BYTES {
            return Err("calendar file is too large".into());
        }
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }
}

impl Database {
    /// Import (or re-import) a calendar from a local `.ics` path or an
    /// `http(s)://` / `webcal://` URL. Events of an earlier import of the
    /// same location are replaced.
    pub fn import_ics(&self, location: &str) -> DataResult<IcsSource> {
        let location = location.trim();
        if location.is_empty() {
            return Err("calendar location is empty".into());
        }
        match fetch(location) {
            Ok(text) => self.import_ics_text(location, &text),
            Err(err) => {
                let conn = self.conn();
                let _ = conn.execute(
                    "UPDATE cm_ics_sources SET last_error = ?2 WHERE location = ?1",
                    params![location, err],
                );
                Err(err)
            }
        }
    }

    /// Store a parsed calendar for `location`, replacing earlier events.
    pub fn import_ics_text(&self, location: &str, text: &str) -> DataResult<IcsSource> {
        if !text.contains("BEGIN:VCALENDAR") {
            return Err("not an iCalendar file (no BEGIN:VCALENDAR)".into());
        }
        let cal = parse_ics(text);
        let now = crate::time::now_ms();
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(sql)?;
        tx.execute(
            "INSERT OR IGNORE INTO cm_ics_sources (location, created_at) VALUES (?1, ?2)",
            params![location, now],
        )
        .map_err(sql)?;
        let id: i64 = tx
            .query_row(
                "SELECT id FROM cm_ics_sources WHERE location = ?1",
                [location],
                |r| r.get(0),
            )
            .map_err(sql)?;
        tx.execute("DELETE FROM cm_ics_events WHERE source_id = ?1", [id])
            .map_err(sql)?;
        {
            let mut insert = tx
                .prepare(
                    "INSERT INTO cm_ics_events
                        (source_id, uid, summary, location, description, start_at, end_at,
                         all_day, rrule, exdates, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                )
                .map_err(sql)?;
            for ev in &cal.events {
                let exdates = (!ev.exdates.is_empty()).then(|| {
                    ev.exdates
                        .iter()
                        .map(i64::to_string)
                        .collect::<Vec<_>>()
                        .join(",")
                });
                insert
                    .execute(params![
                        id,
                        ev.uid,
                        ev.summary,
                        ev.location,
                        ev.description,
                        ev.start_at,
                        ev.end_at,
                        ev.all_day,
                        ev.rrule,
                        exdates,
                        now
                    ])
                    .map_err(sql)?;
            }
        }
        tx.execute(
            "UPDATE cm_ics_sources
             SET name = COALESCE(?2, name), imported_at = ?3, event_count = ?4, last_error = NULL
             WHERE id = ?1",
            params![id, cal.name, now, cal.events.len() as i64],
        )
        .map_err(sql)?;
        tx.commit().map_err(sql)?;
        drop(conn);
        self.list_ics_sources()?
            .into_iter()
            .find(|s| s.id == id)
            .ok_or_else(|| "calendar source vanished".into())
    }

    pub fn list_ics_sources(&self) -> DataResult<Vec<IcsSource>> {
        let conn = self.conn();
        let mut stmt = conn
            .prepare(
                "SELECT id, location, name, imported_at, event_count, last_error
                 FROM cm_ics_sources ORDER BY id",
            )
            .map_err(sql)?;
        let rows = stmt
            .query_map([], |r| {
                Ok(IcsSource {
                    id: r.get(0)?,
                    location: r.get(1)?,
                    name: r.get(2)?,
                    imported_at: r.get(3)?,
                    event_count: r.get(4)?,
                    last_error: r.get(5)?,
                })
            })
            .map_err(sql)?;
        rows.collect::<rusqlite::Result<_>>().map_err(sql)
    }

    /// Remove an imported calendar and its events.
    pub fn delete_ics_source(&self, id: i64) -> DataResult<()> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(sql)?;
        tx.execute("DELETE FROM cm_ics_events WHERE source_id = ?1", [id])
            .map_err(sql)?;
        tx.execute("DELETE FROM cm_ics_sources WHERE id = ?1", [id])
            .map_err(sql)?;
        tx.commit().map_err(sql)
    }

    /// Stored imported events (with their source id) that may have an
    /// occurrence in `[from, to)`: repeating ones are always returned.
    pub(crate) fn ics_events_near(&self, from: i64, to: i64) -> DataResult<Vec<(i64, IcsEvent)>> {
        let conn = self.conn();
        let mut stmt = conn
            .prepare(
                "SELECT source_id, uid, summary, location, description, start_at, end_at,
                        all_day, rrule, exdates
                 FROM cm_ics_events
                 WHERE start_at < ?2 AND (rrule IS NOT NULL OR end_at > ?1)
                 ORDER BY start_at",
            )
            .map_err(sql)?;
        let rows = stmt
            .query_map(params![from, to], |r| {
                let exdates: Option<String> = r.get(9)?;
                Ok((
                    r.get(0)?,
                    IcsEvent {
                        uid: r.get(1)?,
                        summary: r.get(2)?,
                        location: r.get(3)?,
                        description: r.get(4)?,
                        start_at: r.get(5)?,
                        end_at: r.get(6)?,
                        all_day: r.get(7)?,
                        rrule: r.get(8)?,
                        exdates: exdates
                            .unwrap_or_default()
                            .split(',')
                            .filter_map(|v| v.parse().ok())
                            .collect(),
                        recurrence_id: None,
                    },
                ))
            })
            .map_err(sql)?;
        rows.collect::<rusqlite::Result<_>>().map_err(sql)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::days::{day_range, parse_day};

    const FIXTURE: &str = "BEGIN:VCALENDAR\r\n\
VERSION:2.0\r\n\
PRODID:-//Test//EN\r\n\
X-WR-CALNAME:Work\r\n\
BEGIN:VTIMEZONE\r\n\
TZID:Europe/Berlin\r\n\
BEGIN:STANDARD\r\n\
DTSTART:19701025T030000\r\n\
TZOFFSETFROM:+0200\r\n\
TZOFFSETTO:+0100\r\n\
END:STANDARD\r\n\
END:VTIMEZONE\r\n\
BEGIN:VEVENT\r\n\
UID:utc-1\r\n\
DTSTART:20261210T090000Z\r\n\
DTEND:20261210T093000Z\r\n\
SUMMARY:Standup\\, team\r\n\
DESCRIPTION:Line one\\nLine two with a long text that is folded over\r\n\
\x20\x20two lines\r\n\
LOCATION:Room \\;A\r\n\
BEGIN:VALARM\r\n\
ACTION:DISPLAY\r\n\
DESCRIPTION:Reminder\r\n\
TRIGGER:-PT15M\r\n\
END:VALARM\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
UID:allday-1\r\n\
DTSTART;VALUE=DATE:20261224\r\n\
DTEND;VALUE=DATE:20261226\r\n\
SUMMARY:Holidays\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
UID:tz-1\r\n\
DTSTART;TZID=\"Europe/Berlin\":20261211T140000\r\n\
DURATION:PT1H30M\r\n\
SUMMARY:Review\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
UID:gone\r\n\
DTSTART:20261212T100000Z\r\n\
STATUS:CANCELLED\r\n\
SUMMARY:Cancelled\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
UID:no-start\r\n\
SUMMARY:Broken\r\n\
END:VEVENT\r\n\
END:VCALENDAR\r\n";

    fn local(y: i32, m: u32, d: u32, h: u32, min: u32) -> i64 {
        local_at(
            NaiveDate::from_ymd_opt(y, m, d).unwrap(),
            NaiveTime::from_hms_opt(h, min, 0).unwrap(),
        )
    }

    #[test]
    fn parses_utc_all_day_tzid_escapes_and_folding() {
        let cal = parse_ics(FIXTURE);
        assert_eq!(cal.name.as_deref(), Some("Work"));
        assert_eq!(cal.events.len(), 3);

        let e = &cal.events[0];
        assert_eq!(e.summary, "Standup, team");
        assert_eq!(e.location.as_deref(), Some("Room ;A"));
        assert_eq!(
            e.description.as_deref(),
            Some("Line one\nLine two with a long text that is folded over two lines")
        );
        assert_eq!(e.start_at, 1_796_893_200_000); // 2026-12-10T09:00:00Z
        assert_eq!(e.end_at - e.start_at, 30 * 60_000);
        assert!(!e.all_day);

        let h = &cal.events[1];
        assert!(h.all_day);
        assert_eq!(h.start_at, day_range(parse_day("2026-12-24").unwrap()).0);
        assert_eq!(h.end_at, day_range(parse_day("2026-12-26").unwrap()).0);

        // TZID is read as local wall-clock time; DURATION gives the end.
        let r = &cal.events[2];
        assert_eq!(r.start_at, local(2026, 12, 11, 14, 0));
        assert_eq!(r.end_at - r.start_at, 90 * 60_000);
    }

    #[test]
    fn durations() {
        assert_eq!(parse_duration("PT1H30M"), Some(90 * 60_000));
        assert_eq!(parse_duration("P1W"), Some(7 * 86_400_000));
        assert_eq!(parse_duration("P1DT1S"), Some(86_401_000));
        assert_eq!(parse_duration("-PT15M"), Some(-15 * 60_000));
        assert_eq!(parse_duration("P1M"), None);
    }

    fn event(start: i64, len: i64, rrule: &str) -> IcsEvent {
        IcsEvent {
            uid: Some("x".into()),
            summary: "x".into(),
            location: None,
            description: None,
            start_at: start,
            end_at: start + len,
            all_day: false,
            rrule: Some(rrule.into()),
            exdates: vec![],
            recurrence_id: None,
        }
    }

    #[test]
    fn daily_with_count_and_exdate() {
        let start = local(2026, 12, 1, 9, 0);
        let mut ev = event(start, 3_600_000, "FREQ=DAILY;COUNT=5");
        ev.exdates.push(local(2026, 12, 3, 9, 0));
        let occ = expand(&ev, local(2026, 11, 1, 0, 0), local(2027, 1, 1, 0, 0));
        let starts: Vec<i64> = occ.iter().map(|o| o.0).collect();
        assert_eq!(
            starts,
            vec![
                local(2026, 12, 1, 9, 0),
                local(2026, 12, 2, 9, 0),
                local(2026, 12, 4, 9, 0),
                local(2026, 12, 5, 9, 0),
            ]
        );
    }

    #[test]
    fn weekly_byday_interval_until_and_range() {
        // Tue 2026-12-01; every 2 weeks on Tue and Thu until 2026-12-31.
        let start = local(2026, 12, 1, 10, 0);
        let ev = event(
            start,
            1_800_000,
            "FREQ=WEEKLY;INTERVAL=2;BYDAY=TU,TH;UNTIL=20261231T235959Z",
        );
        let occ = expand(&ev, local(2026, 12, 1, 0, 0), local(2027, 2, 1, 0, 0));
        let days: Vec<u32> = occ.iter().map(|o| to_local(o.0).day()).collect();
        assert_eq!(days, vec![1, 3, 15, 17, 29, 31]);
        // Only the part inside the range.
        let occ = expand(&ev, local(2026, 12, 10, 0, 0), local(2026, 12, 16, 0, 0));
        assert_eq!(occ.len(), 1);
    }

    #[test]
    fn old_open_ended_series_reach_the_range() {
        // Started 160 years ago: more steps than MAX_STEPS from DTSTART.
        let start = local(1866, 3, 1, 9, 0);
        let day = |d: u32| local(2026, 12, d, 0, 0);
        let daily = event(start, 3_600_000, "FREQ=DAILY");
        assert_eq!(
            expand(&daily, day(10), day(11)),
            vec![(local(2026, 12, 10, 9, 0), local(2026, 12, 10, 10, 0))]
        );
        let weekly = event(start, 3_600_000, "FREQ=WEEKLY;BYDAY=MO,TH");
        assert_eq!(expand(&weekly, day(7), day(14)).len(), 2);
        let monthly = event(start, 3_600_000, "FREQ=MONTHLY;INTERVAL=2");
        assert_eq!(
            expand(&monthly, local(2026, 1, 1, 0, 0), local(2027, 1, 1, 0, 0)).len(),
            6
        );
    }

    #[test]
    fn monthly_yearly_and_unsupported_rules() {
        let start = local(2026, 1, 31, 8, 0);
        let ev = event(start, 60_000, "FREQ=MONTHLY;COUNT=4");
        let occ = expand(&ev, 0, local(2030, 1, 1, 0, 0));
        // February, April have no 31st: skipped (but counted as steps only
        // when they exist).
        let months: Vec<u32> = occ.iter().map(|o| to_local(o.0).month()).collect();
        assert_eq!(months, vec![1, 3, 5, 7]);
        let ev = event(start, 60_000, "FREQ=YEARLY;UNTIL=20280201");
        assert_eq!(expand(&ev, 0, local(2035, 1, 1, 0, 0)).len(), 3);
        // Unsupported: only the first occurrence.
        let ev = event(start, 60_000, "FREQ=MONTHLY;BYDAY=2TU");
        assert_eq!(
            expand(&ev, 0, local(2035, 1, 1, 0, 0)),
            vec![(start, start + 60_000)]
        );
    }

    #[test]
    fn recurrence_id_override_replaces_one_occurrence() {
        let text = "BEGIN:VCALENDAR\n\
BEGIN:VEVENT\nUID:s\nDTSTART:20261201T090000\nDTEND:20261201T100000\nRRULE:FREQ=DAILY;COUNT=3\nSUMMARY:Sync\nEND:VEVENT\n\
BEGIN:VEVENT\nUID:s\nRECURRENCE-ID:20261202T090000\nDTSTART:20261202T150000\nDTEND:20261202T160000\nSUMMARY:Sync moved\nEND:VEVENT\n\
END:VCALENDAR\n";
        let cal = parse_ics(text);
        let all: Vec<(i64, i64)> = cal
            .events
            .iter()
            .flat_map(|e| expand(e, 0, local(2027, 1, 1, 0, 0)))
            .collect();
        let mut starts: Vec<i64> = all.iter().map(|o| o.0).collect();
        starts.sort();
        assert_eq!(
            starts,
            vec![
                local(2026, 12, 1, 9, 0),
                local(2026, 12, 2, 15, 0),
                local(2026, 12, 3, 9, 0)
            ]
        );
    }

    #[test]
    fn all_day_repeating_keeps_whole_days() {
        let (d0, d1) = day_range(parse_day("2026-03-27").unwrap());
        let ev = IcsEvent {
            all_day: true,
            ..event(d0, d1 - d0, "FREQ=DAILY;COUNT=4")
        };
        for (s, e) in expand(&ev, 0, i64::MAX) {
            assert_eq!(to_local(s).time(), NaiveTime::MIN);
            assert_eq!(to_local(e).time(), NaiveTime::MIN);
        }
    }

    #[test]
    fn import_replaces_events_of_the_same_source() {
        let db = Database::open_in_memory().unwrap();
        let src = db.import_ics_text("C:/cal/work.ics", FIXTURE).unwrap();
        assert_eq!(src.event_count, 3);
        assert_eq!(src.name.as_deref(), Some("Work"));
        let smaller = "BEGIN:VCALENDAR\nBEGIN:VEVENT\nDTSTART:20261210T090000Z\nSUMMARY:Only\nEND:VEVENT\nEND:VCALENDAR\n";
        let again = db.import_ics_text("C:/cal/work.ics", smaller).unwrap();
        assert_eq!(again.id, src.id);
        assert_eq!(again.event_count, 1);
        assert_eq!(again.name.as_deref(), Some("Work"));
        let n: i64 = db
            .conn()
            .query_row("SELECT COUNT(*) FROM cm_ics_events", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 1);
        assert!(db.import_ics_text("x", "hello").is_err());
        db.delete_ics_source(src.id).unwrap();
        assert!(db.list_ics_sources().unwrap().is_empty());
    }

    #[test]
    fn imports_a_local_file_and_reports_missing_ones() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cal.ics");
        std::fs::write(&path, FIXTURE).unwrap();
        let db = Database::open_in_memory().unwrap();
        let src = db.import_ics(path.to_str().unwrap()).unwrap();
        assert_eq!(src.event_count, 3);
        assert!(db
            .import_ics(dir.path().join("missing.ics").to_str().unwrap())
            .is_err());
        assert_eq!(
            http_url("webcal://example.org/a.ics").as_deref(),
            Some("https://example.org/a.ics")
        );
        assert_eq!(http_url("C:/a.ics"), None);
    }
}
