//! SQLite storage.
//!
//! One connection behind a mutex is enough for this workload: the recorder
//! writes a row every few minutes, the AW server a row per heartbeat.

pub mod activity;
pub mod aw;
pub mod calendar;
pub mod categories;
pub mod category_admin;
pub mod day_review;
pub mod days;
pub mod events;
pub mod ics;
pub mod metrics;
pub mod schema;
pub mod schema_v2;
pub mod timeline;
pub mod usage;

use rusqlite::Connection;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

pub struct Database {
    conn: Mutex<Connection>,
}

impl Database {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        Self::from_connection(conn)
    }

    pub fn open_in_memory() -> rusqlite::Result<Self> {
        Self::from_connection(Connection::open_in_memory()?)
    }

    fn from_connection(mut conn: Connection) -> rusqlite::Result<Self> {
        schema::apply(&mut conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn conn(&self) -> MutexGuard<'_, Connection> {
        // A panic while holding the lock leaves the connection usable.
        self.conn
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_a_file_database_twice() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("community.db");
        {
            let db = Database::open(&path).unwrap();
            db.conn()
                .execute(
                    "INSERT INTO settings (key, value, updated_at) VALUES ('k', 'v', 1)",
                    [],
                )
                .unwrap();
        }
        let db = Database::open(&path).unwrap();
        let v: String = db
            .conn()
            .query_row("SELECT value FROM settings WHERE key = 'k'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(v, "v");
    }
}
