//! Storage behind the ActivityWatch-compatible API.
//!
//! `timestamp` is stored as Unix milliseconds, `duration` and `pulsetime`
//! as seconds (the units the AW API uses on the wire).

use super::Database;
use rusqlite::{params, OptionalExtension};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AwBucket {
    pub id: String,
    pub bucket_type: String,
    pub client: String,
    pub hostname: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AwEvent {
    pub id: Option<i64>,
    pub timestamp_ms: i64,
    pub duration_s: f64,
    pub data: serde_json::Value,
}

impl AwEvent {
    pub fn end_ms(&self) -> i64 {
        self.timestamp_ms + (self.duration_s * 1000.0).round() as i64
    }
}

/// What a heartbeat does to the last event of its bucket.
#[derive(Debug, Clone, PartialEq)]
pub enum HeartbeatMerge {
    /// Same data and within `pulsetime` of the last event's end: the last
    /// event grows to this duration (seconds).
    Extend { duration_s: f64 },
    /// Store the heartbeat as a new event.
    Insert,
}

/// ActivityWatch heartbeat semantics: a heartbeat with the same `data` as
/// the bucket's last event, arriving no later than `pulsetime` seconds after
/// that event ended, extends it instead of creating a new event.
pub fn merge_heartbeat(
    last: Option<&AwEvent>,
    heartbeat: &AwEvent,
    pulsetime_s: f64,
) -> HeartbeatMerge {
    let Some(last) = last else {
        return HeartbeatMerge::Insert;
    };
    if last.data != heartbeat.data || heartbeat.timestamp_ms < last.timestamp_ms {
        return HeartbeatMerge::Insert;
    }
    let pulsetime_ms = (pulsetime_s.max(0.0) * 1000.0).round() as i64;
    if heartbeat.timestamp_ms > last.end_ms() + pulsetime_ms {
        return HeartbeatMerge::Insert;
    }
    let reach_s = (heartbeat.timestamp_ms - last.timestamp_ms) as f64 / 1000.0
        + heartbeat.duration_s.max(0.0);
    HeartbeatMerge::Extend {
        duration_s: last.duration_s.max(reach_s),
    }
}

fn row_to_event(row: &rusqlite::Row<'_>) -> rusqlite::Result<AwEvent> {
    let data: String = row.get(3)?;
    Ok(AwEvent {
        id: Some(row.get(0)?),
        timestamp_ms: row.get(1)?,
        duration_s: row.get(2)?,
        data: serde_json::from_str(&data).unwrap_or(serde_json::Value::Null),
    })
}

impl Database {
    pub fn aw_buckets(&self) -> rusqlite::Result<Vec<AwBucket>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT bucket_id, bucket_type, client, hostname, created_at
             FROM activitywatch_buckets ORDER BY bucket_id",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(AwBucket {
                    id: r.get(0)?,
                    bucket_type: r.get(1)?,
                    client: r.get(2)?,
                    hostname: r.get(3)?,
                    created_at: r.get(4)?,
                })
            })?
            .collect();
        rows
    }

    pub fn aw_bucket(&self, id: &str) -> rusqlite::Result<Option<AwBucket>> {
        self.conn()
            .query_row(
                "SELECT bucket_id, bucket_type, client, hostname, created_at
                 FROM activitywatch_buckets WHERE bucket_id = ?1",
                [id],
                |r| {
                    Ok(AwBucket {
                        id: r.get(0)?,
                        bucket_type: r.get(1)?,
                        client: r.get(2)?,
                        hostname: r.get(3)?,
                        created_at: r.get(4)?,
                    })
                },
            )
            .optional()
    }

    /// Returns false when the bucket already existed (nothing changed).
    pub fn aw_create_bucket(
        &self,
        id: &str,
        bucket_type: &str,
        client: &str,
        hostname: &str,
    ) -> rusqlite::Result<bool> {
        let changed = self.conn().execute(
            "INSERT OR IGNORE INTO activitywatch_buckets (bucket_id, bucket_type, client, hostname, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id, bucket_type, client, hostname, crate::time::now_ms()],
        )?;
        Ok(changed > 0)
    }

    /// Returns false when there was no such bucket.
    pub fn aw_delete_bucket(&self, id: &str) -> rusqlite::Result<bool> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute(
            "DELETE FROM activitywatch_events WHERE bucket_id = ?1",
            [id],
        )?;
        let n = tx.execute(
            "DELETE FROM activitywatch_buckets WHERE bucket_id = ?1",
            [id],
        )?;
        tx.commit()?;
        Ok(n > 0)
    }

    pub fn aw_insert_event(
        &self,
        bucket_id: &str,
        event: &AwEvent,
        pulsetime_s: f64,
    ) -> rusqlite::Result<i64> {
        let conn = self.conn();
        conn.execute(
            "INSERT INTO activitywatch_events (bucket_id, timestamp, duration, data, pulsetime, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                bucket_id,
                event.timestamp_ms,
                event.duration_s.max(0.0),
                event.data.to_string(),
                pulsetime_s,
                crate::time::now_ms()
            ],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// Newest first, like the AW API. `limit < 0` means no limit.
    pub fn aw_events(
        &self,
        bucket_id: &str,
        start_ms: Option<i64>,
        end_ms: Option<i64>,
        limit: i64,
    ) -> rusqlite::Result<Vec<AwEvent>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, timestamp, duration, data FROM activitywatch_events
             WHERE bucket_id = ?1
               AND (?2 IS NULL OR timestamp + CAST(duration * 1000 AS INTEGER) >= ?2)
               AND (?3 IS NULL OR timestamp <= ?3)
             ORDER BY timestamp DESC, id DESC
             LIMIT ?4",
        )?;
        let rows = stmt
            .query_map(params![bucket_id, start_ms, end_ms, limit], row_to_event)?
            .collect();
        rows
    }

    /// Apply a heartbeat and return the event it produced or extended.
    pub fn aw_heartbeat(
        &self,
        bucket_id: &str,
        heartbeat: &AwEvent,
        pulsetime_s: f64,
    ) -> rusqlite::Result<AwEvent> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let last = tx
            .query_row(
                "SELECT id, timestamp, duration, data FROM activitywatch_events
                 WHERE bucket_id = ?1 ORDER BY timestamp DESC, id DESC LIMIT 1",
                [bucket_id],
                row_to_event,
            )
            .optional()?;
        let result = match (merge_heartbeat(last.as_ref(), heartbeat, pulsetime_s), last) {
            (HeartbeatMerge::Extend { duration_s }, Some(mut last)) => {
                tx.execute(
                    "UPDATE activitywatch_events SET duration = ?1, pulsetime = ?2 WHERE id = ?3",
                    params![duration_s, pulsetime_s, last.id],
                )?;
                last.duration_s = duration_s;
                last
            }
            _ => {
                tx.execute(
                    "INSERT INTO activitywatch_events (bucket_id, timestamp, duration, data, pulsetime, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![
                        bucket_id,
                        heartbeat.timestamp_ms,
                        heartbeat.duration_s.max(0.0),
                        heartbeat.data.to_string(),
                        pulsetime_s,
                        crate::time::now_ms()
                    ],
                )?;
                AwEvent {
                    id: Some(tx.last_insert_rowid()),
                    ..heartbeat.clone()
                }
            }
        };
        tx.commit()?;
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ev(ts: i64, dur: f64, data: serde_json::Value) -> AwEvent {
        AwEvent {
            id: None,
            timestamp_ms: ts,
            duration_s: dur,
            data,
        }
    }

    #[test]
    fn heartbeat_within_pulsetime_extends() {
        let last = ev(0, 10.0, json!({"url": "a"}));
        // ends at 10 s; heartbeat at 15 s with pulsetime 10 s -> merge
        let hb = ev(15_000, 0.0, json!({"url": "a"}));
        assert_eq!(
            merge_heartbeat(Some(&last), &hb, 10.0),
            HeartbeatMerge::Extend { duration_s: 15.0 }
        );
    }

    #[test]
    fn heartbeat_after_pulsetime_or_with_other_data_inserts() {
        let last = ev(0, 10.0, json!({"url": "a"}));
        assert_eq!(
            merge_heartbeat(Some(&last), &ev(25_000, 0.0, json!({"url": "a"})), 10.0),
            HeartbeatMerge::Insert
        );
        assert_eq!(
            merge_heartbeat(Some(&last), &ev(5_000, 0.0, json!({"url": "b"})), 10.0),
            HeartbeatMerge::Insert
        );
        assert_eq!(
            merge_heartbeat(None, &ev(5_000, 0.0, json!({})), 10.0),
            HeartbeatMerge::Insert
        );
        // older than the last event
        let later = ev(50_000, 1.0, json!({"url": "a"}));
        assert_eq!(
            merge_heartbeat(Some(&later), &ev(40_000, 0.0, json!({"url": "a"})), 60.0),
            HeartbeatMerge::Insert
        );
    }

    #[test]
    fn heartbeat_inside_the_event_never_shrinks_it() {
        let last = ev(0, 30.0, json!({"x": 1}));
        let hb = ev(5_000, 0.0, json!({"x": 1}));
        assert_eq!(
            merge_heartbeat(Some(&last), &hb, 1.0),
            HeartbeatMerge::Extend { duration_s: 30.0 }
        );
    }

    #[test]
    fn stored_heartbeats_merge_into_one_event() {
        let db = Database::open_in_memory().unwrap();
        assert!(db
            .aw_create_bucket("aw-watcher-web-test", "web.tab.current", "test", "host")
            .unwrap());
        assert!(!db
            .aw_create_bucket("aw-watcher-web-test", "web.tab.current", "test", "host")
            .unwrap());
        let data = json!({"url": "https://github.com/", "title": "GitHub"});
        for i in 0..5 {
            db.aw_heartbeat(
                "aw-watcher-web-test",
                &ev(1_000_000 + i * 1_000, 0.0, data.clone()),
                60.0,
            )
            .unwrap();
        }
        db.aw_heartbeat(
            "aw-watcher-web-test",
            &ev(1_010_000, 0.0, json!({"url": "https://x.com/"})),
            60.0,
        )
        .unwrap();
        let events = db.aw_events("aw-watcher-web-test", None, None, -1).unwrap();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].data["url"], "https://x.com/");
        assert_eq!(events[1].duration_s, 4.0);
        assert!(db.aw_delete_bucket("aw-watcher-web-test").unwrap());
        assert!(db
            .aw_events("aw-watcher-web-test", None, None, -1)
            .unwrap()
            .is_empty());
        assert!(!db.aw_delete_bucket("aw-watcher-web-test").unwrap());
    }

    #[test]
    fn events_filter_by_time_and_limit() {
        let db = Database::open_in_memory().unwrap();
        db.aw_create_bucket("b", "t", "c", "h").unwrap();
        for i in 0..10 {
            db.aw_insert_event("b", &ev(i * 10_000, 1.0, json!({"i": i})), 0.0)
                .unwrap();
        }
        assert_eq!(db.aw_events("b", None, None, 3).unwrap().len(), 3);
        let window = db.aw_events("b", Some(20_000), Some(50_000), -1).unwrap();
        let ids: Vec<i64> = window
            .iter()
            .map(|e| e.data["i"].as_i64().unwrap())
            .collect();
        assert_eq!(ids, vec![5, 4, 3, 2]);
    }
}
