//! Writers for `app_events` and `afk_sessions`.

use super::Database;
use rusqlite::params;

/// One finished activity segment, ready to be stored.
#[derive(Debug, Clone, PartialEq)]
pub struct AppEventRow {
    pub started_at: i64,
    pub ended_at: i64,
    pub app: String,
    pub exe_path: Option<String>,
    pub process_id: Option<u32>,
    pub window_title: Option<String>,
    pub url: Option<String>,
    pub domain: Option<String>,
    pub category_id: Option<i64>,
    pub productivity_score: f64,
}

/// `afk_sessions.source` for sessions derived from OS idle time.
pub const AFK_SOURCE_OS_IDLE: &str = "os_idle";

impl Database {
    pub fn insert_app_event(&self, row: &AppEventRow) -> rusqlite::Result<Option<i64>> {
        if row.ended_at <= row.started_at {
            return Ok(None);
        }
        let conn = self.conn();
        conn.execute(
            "INSERT INTO app_events
                (started_at, ended_at, app, exe_path, process_id, window_title, url, domain,
                 category_id, productivity_score, is_idle, meta, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 0, NULL, ?11)",
            params![
                row.started_at,
                row.ended_at,
                row.app,
                row.exe_path,
                row.process_id,
                row.window_title,
                row.url,
                row.domain,
                row.category_id,
                row.productivity_score,
                crate::time::now_ms()
            ],
        )?;
        Ok(Some(conn.last_insert_rowid()))
    }

    pub fn insert_afk_session(
        &self,
        started_at: i64,
        ended_at: i64,
    ) -> rusqlite::Result<Option<i64>> {
        if ended_at <= started_at {
            return Ok(None);
        }
        let conn = self.conn();
        conn.execute(
            "INSERT INTO afk_sessions (started_at, ended_at, duration_ms, source, confidence, created_at)
             VALUES (?1, ?2, ?3, ?4, 1.0, ?5)",
            params![
                started_at,
                ended_at,
                ended_at - started_at,
                AFK_SOURCE_OS_IDLE,
                crate::time::now_ms()
            ],
        )?;
        Ok(Some(conn.last_insert_rowid()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_segments_are_not_written() {
        let db = Database::open_in_memory().unwrap();
        let row = AppEventRow {
            started_at: 10,
            ended_at: 10,
            app: "x".into(),
            exe_path: None,
            process_id: None,
            window_title: None,
            url: None,
            domain: None,
            category_id: None,
            productivity_score: 0.5,
        };
        assert_eq!(db.insert_app_event(&row).unwrap(), None);
        assert_eq!(db.insert_afk_session(5, 5).unwrap(), None);
        let id = db.insert_afk_session(5, 105).unwrap();
        assert!(id.is_some());
        let (dur, src): (i64, String) = db
            .conn()
            .query_row("SELECT duration_ms, source FROM afk_sessions", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(dur, 100);
        assert_eq!(src, AFK_SOURCE_OS_IDLE);
    }
}
