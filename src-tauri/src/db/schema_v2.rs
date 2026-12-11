//! Layout step 2: planned calendar blocks, imported ICS calendars and day
//! notes. Every table is new and prefixed `cm_`, so it never collides with
//! a table of the full LogAgent.
//!
//! Units: `*_at` columns are Unix milliseconds (UTC); `day` columns are the
//! local calendar date as `YYYY-MM-DD`.

pub const DDL: &str = r#"
CREATE TABLE IF NOT EXISTS cm_planned_blocks (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    title TEXT NOT NULL,
    category_id INTEGER,
    start_at INTEGER NOT NULL,
    end_at INTEGER NOT NULL,
    -- none | daily | weekdays | weekly
    recurrence TEXT NOT NULL DEFAULT 'none',
    -- last local day (inclusive) a repeating block occurs on; NULL = no end
    repeat_until TEXT,
    notes TEXT,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_cm_planned_blocks_start ON cm_planned_blocks (start_at);

CREATE TABLE IF NOT EXISTS cm_ics_sources (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    -- local file path or http(s) URL, exactly as the user gave it
    location TEXT NOT NULL,
    name TEXT,
    imported_at INTEGER,
    event_count INTEGER NOT NULL DEFAULT 0,
    last_error TEXT,
    created_at INTEGER NOT NULL
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_cm_ics_sources_location ON cm_ics_sources (location);

CREATE TABLE IF NOT EXISTS cm_ics_events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    source_id INTEGER NOT NULL,
    uid TEXT,
    summary TEXT NOT NULL,
    location TEXT,
    description TEXT,
    start_at INTEGER NOT NULL,
    end_at INTEGER NOT NULL,
    all_day BOOLEAN NOT NULL DEFAULT 0,
    -- the raw RRULE value, expanded at read time
    rrule TEXT,
    -- excluded occurrence starts, comma-separated Unix ms
    exdates TEXT,
    created_at INTEGER NOT NULL,
    FOREIGN KEY (source_id) REFERENCES cm_ics_sources (id)
);
CREATE INDEX IF NOT EXISTS idx_cm_ics_events_source ON cm_ics_events (source_id);
CREATE INDEX IF NOT EXISTS idx_cm_ics_events_start ON cm_ics_events (start_at);

CREATE TABLE IF NOT EXISTS cm_day_notes (
    day TEXT PRIMARY KEY NOT NULL,
    note TEXT NOT NULL DEFAULT '',
    closed_at INTEGER,
    updated_at INTEGER NOT NULL
);
"#;
