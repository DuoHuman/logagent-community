//! Local calendar days.
//!
//! Every "day", "hour" and "week" in the data commands is in the local time
//! zone of the computer (`chrono::Local`), while stored timestamps stay Unix
//! milliseconds (UTC). A day is `[local midnight, next local midnight)`, so
//! on a daylight-saving change a day lasts 23 or 25 hours. Weeks start on
//! Monday. When a local wall-clock time does not exist (the hour skipped by
//! a DST change) the first existing moment after it is used; when it exists
//! twice the earlier one is used.

use chrono::{
    DateTime, Datelike, Duration, Local, LocalResult, NaiveDate, NaiveDateTime, NaiveTime,
    TimeZone, Timelike,
};

pub const DAY_FORMAT: &str = "%Y-%m-%d";
pub const HOUR_MS: i64 = 3_600_000;

/// `YYYY-MM-DD` -> date.
pub fn parse_day(value: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(value.trim(), DAY_FORMAT)
        .map_err(|_| format!("invalid date '{value}', expected YYYY-MM-DD"))
}

pub fn format_day(date: NaiveDate) -> String {
    date.format(DAY_FORMAT).to_string()
}

/// Unix ms of a local wall-clock moment.
pub fn local_ms(naive: NaiveDateTime) -> i64 {
    let mut probe = naive;
    // A skipped wall-clock time: step forward in 15-minute steps until it
    // exists (DST gaps are at most an hour or two).
    for _ in 0..16 {
        match Local.from_local_datetime(&probe) {
            LocalResult::Single(t) => return t.timestamp_millis(),
            LocalResult::Ambiguous(a, b) => return a.timestamp_millis().min(b.timestamp_millis()),
            LocalResult::None => probe += Duration::minutes(15),
        }
    }
    // Should not happen; fall back to reading the wall clock as UTC.
    naive.and_utc().timestamp_millis()
}

/// Unix ms of `date` at `time`, local.
pub fn local_at(date: NaiveDate, time: NaiveTime) -> i64 {
    local_ms(date.and_time(time))
}

/// Unix ms of local midnight at the start of `date`.
pub fn day_start(date: NaiveDate) -> i64 {
    local_at(date, NaiveTime::MIN)
}

/// `[start, end)` of a local day in Unix ms.
pub fn day_range(date: NaiveDate) -> (i64, i64) {
    (day_start(date), day_start(date + Duration::days(1)))
}

pub fn to_local(ms: i64) -> DateTime<Local> {
    match Local.timestamp_millis_opt(ms) {
        LocalResult::Single(t) => t,
        LocalResult::Ambiguous(t, _) => t,
        LocalResult::None => Local.timestamp_millis_opt(0).unwrap(),
    }
}

/// The local date a moment falls on.
pub fn local_date(ms: i64) -> NaiveDate {
    to_local(ms).date_naive()
}

/// Monday of the week `date` is in.
pub fn week_start(date: NaiveDate) -> NaiveDate {
    date - Duration::days(date.weekday().num_days_from_monday() as i64)
}

/// Start of the local hour a moment falls in.
pub fn hour_floor(ms: i64) -> i64 {
    let t = to_local(ms);
    let floored = t
        .date_naive()
        .and_hms_opt(t.hour(), 0, 0)
        .expect("valid hour");
    // The hour start read back as local; never later than `ms` itself.
    local_ms(floored).min(ms)
}

/// Local hour boundaries covering `[start, end)`: the first value is the
/// start of the hour `start` falls in, the last is `>= end`. Steps are one
/// real hour, so a DST change shows as an hour label repeated or skipped.
pub fn hour_boundaries(start: i64, end: i64) -> Vec<i64> {
    let mut out = Vec::new();
    if end <= start {
        return out;
    }
    let mut t = hour_floor(start);
    out.push(t);
    while t < end {
        t += HOUR_MS;
        out.push(t);
    }
    out
}

/// Today's local date.
pub fn today() -> NaiveDate {
    Local::now().date_naive()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_formats_days() {
        let d = parse_day("2026-12-10").unwrap();
        assert_eq!(format_day(d), "2026-12-10");
        assert!(parse_day("10.12.2026").is_err());
    }

    #[test]
    fn a_day_is_local_midnight_to_local_midnight() {
        let d = parse_day("2026-06-15").unwrap();
        let (start, end) = day_range(d);
        assert_eq!(local_date(start), d);
        assert_eq!(local_date(end - 1), d);
        assert_eq!(local_date(end), d + Duration::days(1));
        let len = end - start;
        assert!((23 * HOUR_MS..=25 * HOUR_MS).contains(&len));
    }

    #[test]
    fn weeks_start_on_monday() {
        let thu = parse_day("2026-12-10").unwrap();
        assert_eq!(format_day(week_start(thu)), "2026-12-07");
        let mon = parse_day("2026-12-07").unwrap();
        assert_eq!(week_start(mon), mon);
    }

    #[test]
    fn hour_boundaries_cover_the_range() {
        let (start, _) = day_range(parse_day("2026-03-03").unwrap());
        let b = hour_boundaries(start + 90 * 60_000, start + 3 * HOUR_MS);
        assert_eq!(b.first().copied(), Some(start + HOUR_MS));
        assert_eq!(b.last().copied(), Some(start + 3 * HOUR_MS));
        assert_eq!(b.len(), 3);
        assert!(hour_boundaries(10, 10).is_empty());
    }
}
