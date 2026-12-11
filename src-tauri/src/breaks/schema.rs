//! Layout step 3: break history and the gamification tables.
//!
//! All tables carry a `cm_` prefix so they never meet a table of the same
//! name with other columns in another edition. Times are Unix milliseconds
//! (UTC); `day` columns are local calendar days as `YYYY-MM-DD`.

pub const DDL_V3: &str = r#"
CREATE TABLE IF NOT EXISTS cm_break_history (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    kind TEXT NOT NULL,
    scheduled_at INTEGER NOT NULL,
    started_at INTEGER,
    ended_at INTEGER NOT NULL,
    outcome TEXT NOT NULL,
    postpone_count INTEGER NOT NULL DEFAULT 0,
    planned_secs INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_cm_break_history_time ON cm_break_history (scheduled_at);

CREATE TABLE IF NOT EXISTS cm_xp_ledger (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    source TEXT NOT NULL,
    ref TEXT NOT NULL,
    amount INTEGER NOT NULL,
    at INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    UNIQUE (source, ref)
);
CREATE INDEX IF NOT EXISTS idx_cm_xp_ledger_at ON cm_xp_ledger (at);

CREATE TABLE IF NOT EXISTS cm_achievements (
    id TEXT PRIMARY KEY NOT NULL,
    unlocked_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS cm_active_days (
    day TEXT PRIMARY KEY NOT NULL,
    active_ms INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
"#;

pub fn apply_v3(tx: &rusqlite::Transaction) -> rusqlite::Result<()> {
    tx.execute_batch(DDL_V3)
}

#[cfg(test)]
mod tests {
    use crate::db::schema::{apply, SCHEMA_VERSION};
    use rusqlite::Connection;

    fn has_table(conn: &Connection, name: &str) -> bool {
        conn.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
            [name],
            |r| r.get::<_, i64>(0),
        )
        .unwrap()
            == 1
    }

    #[test]
    fn step_three_creates_prefixed_tables_and_is_recorded() {
        let mut conn = Connection::open_in_memory().unwrap();
        apply(&mut conn).unwrap();
        for t in [
            "cm_break_history",
            "cm_xp_ledger",
            "cm_achievements",
            "cm_active_days",
        ] {
            assert!(has_table(&conn, t), "{t}");
        }
        let versions: Vec<i64> = conn
            .prepare("SELECT version FROM schema_version ORDER BY version")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert!(versions.contains(&1) && versions.contains(&3));
        assert_eq!(*versions.last().unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn a_missing_step_runs_even_when_a_later_one_is_recorded() {
        let mut conn = Connection::open_in_memory().unwrap();
        apply(&mut conn).unwrap();
        conn.execute_batch("DROP TABLE cm_achievements; DELETE FROM schema_version WHERE version = 3; INSERT INTO schema_version VALUES (7, 0);")
            .unwrap();
        apply(&mut conn).unwrap();
        assert!(has_table(&conn, "cm_achievements"));
    }
}
