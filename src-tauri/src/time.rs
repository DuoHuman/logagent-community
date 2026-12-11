//! Wall-clock helpers. All stored timestamps are Unix milliseconds (UTC).

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}
