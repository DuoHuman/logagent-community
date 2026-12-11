//! Database schema and the starter category set.
//!
//! Column names and types follow the LogAgent data layout for every column
//! that is kept, so a database written by this edition can later be opened
//! by the full LogAgent, which adds its own columns and tables on top.
//! Everything is `CREATE ... IF NOT EXISTS` / `INSERT OR IGNORE`, so
//! running it on every start is safe.
//!
//! Units: every `*_at` column is Unix time in milliseconds (UTC);
//! `activitywatch_events.duration` and `pulsetime` are seconds, as in the
//! ActivityWatch API.

use rusqlite::{params, Connection};

/// Version of the base layout in `DDL`.
pub const BASE_SCHEMA_VERSION: i64 = 1;

/// One additive layout step on top of the base layout.
pub struct Migration {
    pub version: i64,
    pub sql: &'static str,
}

/// Additive steps, applied in this order, each once. New steps are
/// appended at the end with the next version number; a step never changes
/// or drops what an earlier step created. New tables use names that do not
/// exist in the full LogAgent (prefix `cm_`).
pub const MIGRATIONS: &[Migration] = &[
    // v2: calendar blocks, ICS import and day notes.
    Migration {
        version: 2,
        sql: super::schema_v2::DDL,
    },
    // v3: break history and the gamification tables.
    Migration {
        version: 3,
        sql: crate::breaks::schema::DDL_V3,
    },
];

/// Current layout version: the last migration step.
pub const SCHEMA_VERSION: i64 = MIGRATIONS[MIGRATIONS.len() - 1].version;

const DDL: &str = r#"
CREATE TABLE IF NOT EXISTS schema_version (
    version INTEGER PRIMARY KEY,
    applied_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY NOT NULL,
    value TEXT NOT NULL,
    description TEXT,
    updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS categories (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    description TEXT,
    default_productivity REAL NOT NULL DEFAULT 0.0,
    color TEXT NOT NULL DEFAULT '#6B7280',
    is_productive BOOLEAN NOT NULL DEFAULT 0,
    productivity_bucket TEXT NOT NULL DEFAULT 'neutral',
    created_at INTEGER NOT NULL
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_categories_name ON categories (name);

CREATE TABLE IF NOT EXISTS category_rules (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    category_id INTEGER NOT NULL,
    rule_type TEXT NOT NULL,
    pattern TEXT NOT NULL,
    process_name TEXT,
    window_title_pattern TEXT,
    window_subtitle_pattern TEXT,
    rule_bucket TEXT,
    priority INTEGER NOT NULL DEFAULT 0,
    productivity_score REAL,
    is_active BOOLEAN NOT NULL DEFAULT 1,
    created_at INTEGER NOT NULL,
    FOREIGN KEY (category_id) REFERENCES categories (id)
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_category_rules_unique
    ON category_rules (
        category_id,
        rule_type,
        pattern,
        COALESCE(process_name, ''),
        COALESCE(window_title_pattern, ''),
        COALESCE(window_subtitle_pattern, ''),
        COALESCE(rule_bucket, '')
    );

CREATE TABLE IF NOT EXISTS app_events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    started_at INTEGER NOT NULL,
    ended_at INTEGER NOT NULL,
    app TEXT NOT NULL,
    exe_path TEXT,
    process_id INTEGER,
    window_title TEXT,
    url TEXT,
    domain TEXT,
    category_id INTEGER,
    productivity_score REAL NOT NULL DEFAULT 0.0,
    is_idle BOOLEAN NOT NULL DEFAULT 0,
    meta TEXT,
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_app_events_time ON app_events (started_at, ended_at);
CREATE INDEX IF NOT EXISTS idx_app_events_ended_at ON app_events (ended_at);
CREATE INDEX IF NOT EXISTS idx_app_events_app_time ON app_events (app, started_at);
CREATE INDEX IF NOT EXISTS idx_app_events_domain_time ON app_events (domain, started_at) WHERE domain IS NOT NULL;

CREATE TABLE IF NOT EXISTS afk_sessions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    started_at INTEGER NOT NULL,
    ended_at INTEGER NOT NULL,
    duration_ms INTEGER NOT NULL DEFAULT 0,
    source TEXT NOT NULL,
    confidence REAL NOT NULL DEFAULT 1.0,
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_afk_sessions_time ON afk_sessions (started_at, ended_at);

CREATE TABLE IF NOT EXISTS activitywatch_buckets (
    bucket_id TEXT PRIMARY KEY,
    bucket_type TEXT NOT NULL,
    client TEXT NOT NULL,
    hostname TEXT NOT NULL,
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS activitywatch_events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    bucket_id TEXT NOT NULL,
    timestamp INTEGER NOT NULL,
    duration REAL NOT NULL,
    data TEXT NOT NULL,
    pulsetime REAL NOT NULL DEFAULT 5.0,
    created_at INTEGER NOT NULL DEFAULT (strftime('%s', 'now') * 1000),
    FOREIGN KEY (bucket_id) REFERENCES activitywatch_buckets (bucket_id)
);
CREATE INDEX IF NOT EXISTS idx_activitywatch_events_bucket_timestamp ON activitywatch_events (bucket_id, timestamp);
CREATE INDEX IF NOT EXISTS idx_activitywatch_events_timestamp ON activitywatch_events (timestamp);
"#;

/// Productivity label of a category. Stored in
/// `categories.productivity_bucket` and turned into
/// `app_events.productivity_score` when an event is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Label {
    Productive,
    Neutral,
    Distracting,
}

impl Label {
    /// Spelling stored in the database.
    pub fn as_db(self) -> &'static str {
        match self {
            Label::Productive => "productive",
            Label::Neutral => "neutral",
            Label::Distracting => "distractive",
        }
    }

    /// Accepts both spellings of the distracting label.
    pub fn from_db(value: &str) -> Label {
        match value.trim().to_ascii_lowercase().as_str() {
            "productive" => Label::Productive,
            "distractive" | "distracting" => Label::Distracting,
            _ => Label::Neutral,
        }
    }

    /// 1.0 / 0.5 / 0.0
    pub fn score(self) -> f64 {
        match self {
            Label::Productive => 1.0,
            Label::Neutral => 0.5,
            Label::Distracting => 0.0,
        }
    }
}

/// The 18 starter categories with fixed ids. The ids and names are part of
/// the data layout: they must never be renumbered.
/// (id, name, description, default_productivity, color, label)
pub const STARTER_CATEGORIES: [(i64, &str, &str, f64, &str, Label); 18] = [
    (
        1,
        "Development",
        "Software development and coding",
        0.9,
        "#10B981",
        Label::Productive,
    ),
    (
        2,
        "Design",
        "Graphic design and UI/UX work",
        0.8,
        "#8B5CF6",
        Label::Productive,
    ),
    (
        3,
        "Writing",
        "Documentation and content creation",
        0.7,
        "#06B6D4",
        Label::Productive,
    ),
    (
        4,
        "Research",
        "Research and learning activities",
        0.6,
        "#F59E0B",
        Label::Neutral,
    ),
    (
        5,
        "Learning",
        "Educational content and courses",
        0.8,
        "#6366F1",
        Label::Productive,
    ),
    (
        6,
        "Communication",
        "Email, chat, and meetings",
        0.3,
        "#3B82F6",
        Label::Neutral,
    ),
    (
        7,
        "Social",
        "Social media and networking",
        -0.4,
        "#EC4899",
        Label::Distracting,
    ),
    (
        8,
        "Browsing",
        "Web browsing and casual internet use",
        0.1,
        "#6B7280",
        Label::Neutral,
    ),
    (
        9,
        "Video",
        "YouTube, Netflix and video streaming",
        -0.3,
        "#F43F5E",
        Label::Distracting,
    ),
    (
        10,
        "Entertainment",
        "Games, videos, and entertainment",
        -0.2,
        "#EF4444",
        Label::Distracting,
    ),
    (
        11,
        "Games",
        "Gaming activities",
        -0.8,
        "#D946EF",
        Label::Distracting,
    ),
    (
        12,
        "Utilities",
        "System tools and background utilities",
        0.3,
        "#94A3B8",
        Label::Neutral,
    ),
    (
        13,
        "System",
        "System administration and maintenance",
        0.5,
        "#84CC16",
        Label::Neutral,
    ),
    (
        14,
        "Finance",
        "Banking, trading and financial management",
        0.4,
        "#10B981",
        Label::Neutral,
    ),
    (
        15,
        "Office",
        "Spreadsheets, presentations and office work",
        0.7,
        "#F97316",
        Label::Productive,
    ),
    (
        16,
        "Health",
        "Fitness, health and wellbeing",
        0.5,
        "#14B8A6",
        Label::Neutral,
    ),
    (
        17,
        "Shopping",
        "Online shopping and e-commerce",
        -0.1,
        "#FBBF24",
        Label::Distracting,
    ),
    (
        18,
        "Idle",
        "Away from keyboard / no activity",
        -1.0,
        "#9CA3AF",
        Label::Distracting,
    ),
];

/// Priority of the starter rules. Rules the user creates get a higher one
/// (see `categories::USER_RULE_PRIORITY`) and therefore win.
pub const STARTER_RULE_PRIORITY: i64 = 10;

/// A small, generic starter rule set: obvious applications and websites.
/// (category name, rule_type `app` | `domain`, pattern)
///
/// `app` patterns are the lowercase executable name without `.exe`.
/// `domain` patterns match the domain itself and its subdomains.
pub const STARTER_RULES: &[(&str, &str, &str)] = &[
    // Editors and IDEs
    ("Development", "app", "code"),
    ("Development", "app", "codium"),
    ("Development", "app", "devenv"),
    ("Development", "app", "idea64"),
    ("Development", "app", "idea"),
    ("Development", "app", "pycharm64"),
    ("Development", "app", "webstorm64"),
    ("Development", "app", "rider64"),
    ("Development", "app", "clion64"),
    ("Development", "app", "goland64"),
    ("Development", "app", "android studio"),
    ("Development", "app", "studio64"),
    ("Development", "app", "sublime_text"),
    ("Development", "app", "notepad++"),
    ("Development", "app", "zed"),
    ("Development", "app", "nvim"),
    ("Development", "app", "vim"),
    ("Development", "app", "emacs"),
    ("Development", "app", "xcode"),
    // Terminals
    ("Development", "app", "windowsterminal"),
    ("Development", "app", "powershell"),
    ("Development", "app", "pwsh"),
    ("Development", "app", "cmd"),
    ("Development", "app", "wezterm-gui"),
    ("Development", "app", "alacritty"),
    ("Development", "app", "kitty"),
    ("Development", "app", "iterm2"),
    ("Development", "app", "terminal"),
    ("Development", "app", "gnome-terminal-server"),
    ("Development", "app", "konsole"),
    // Developer websites
    ("Development", "domain", "github.com"),
    ("Development", "domain", "gitlab.com"),
    ("Development", "domain", "stackoverflow.com"),
    ("Development", "domain", "developer.mozilla.org"),
    ("Development", "domain", "docs.rs"),
    ("Development", "domain", "crates.io"),
    ("Development", "domain", "npmjs.com"),
    ("Development", "domain", "pypi.org"),
    // Design
    ("Design", "app", "figma"),
    ("Design", "app", "photoshop"),
    ("Design", "app", "illustrator"),
    ("Design", "app", "inkscape"),
    ("Design", "app", "gimp-2.10"),
    ("Design", "app", "blender"),
    ("Design", "domain", "figma.com"),
    // Writing and notes
    ("Writing", "app", "winword"),
    ("Writing", "app", "obsidian"),
    ("Writing", "app", "notion"),
    ("Writing", "domain", "docs.google.com"),
    ("Writing", "domain", "notion.so"),
    // Office
    ("Office", "app", "excel"),
    ("Office", "app", "powerpnt"),
    ("Office", "app", "onenote"),
    ("Office", "app", "soffice"),
    ("Office", "domain", "sheets.google.com"),
    // Communication
    ("Communication", "app", "outlook"),
    ("Communication", "app", "thunderbird"),
    ("Communication", "app", "slack"),
    ("Communication", "app", "telegram"),
    ("Communication", "app", "discord"),
    ("Communication", "app", "teams"),
    ("Communication", "app", "ms-teams"),
    ("Communication", "app", "zoom"),
    ("Communication", "app", "whatsapp"),
    ("Communication", "app", "signal"),
    ("Communication", "domain", "mail.google.com"),
    ("Communication", "domain", "outlook.live.com"),
    ("Communication", "domain", "web.telegram.org"),
    ("Communication", "domain", "meet.google.com"),
    ("Communication", "domain", "app.slack.com"),
    // Browsers without a known site
    ("Browsing", "app", "chrome"),
    ("Browsing", "app", "firefox"),
    ("Browsing", "app", "msedge"),
    ("Browsing", "app", "brave"),
    ("Browsing", "app", "opera"),
    ("Browsing", "app", "vivaldi"),
    ("Browsing", "app", "safari"),
    // Video and entertainment
    ("Video", "app", "vlc"),
    ("Video", "domain", "youtube.com"),
    ("Video", "domain", "netflix.com"),
    ("Video", "domain", "twitch.tv"),
    ("Video", "domain", "vimeo.com"),
    ("Entertainment", "app", "spotify"),
    ("Games", "app", "steam"),
    ("Games", "app", "epicgameslauncher"),
    // Social
    ("Social", "domain", "x.com"),
    ("Social", "domain", "twitter.com"),
    ("Social", "domain", "facebook.com"),
    ("Social", "domain", "instagram.com"),
    ("Social", "domain", "reddit.com"),
    ("Social", "domain", "linkedin.com"),
    ("Social", "domain", "tiktok.com"),
    // Learning and reference
    ("Learning", "domain", "coursera.org"),
    ("Learning", "domain", "udemy.com"),
    ("Learning", "domain", "khanacademy.org"),
    ("Research", "domain", "wikipedia.org"),
    ("Research", "domain", "scholar.google.com"),
    // Shopping
    ("Shopping", "domain", "amazon.com"),
    ("Shopping", "domain", "ebay.com"),
    // System
    ("System", "app", "explorer"),
    ("System", "app", "taskmgr"),
    ("System", "app", "mmc"),
    ("System", "app", "regedit"),
    ("System", "app", "finder"),
    ("Utilities", "app", "keepass"),
    ("Utilities", "app", "1password"),
];

/// Create every table and seed the starter categories and rules.
pub fn apply(conn: &mut Connection) -> rusqlite::Result<()> {
    let tx = conn.transaction()?;
    tx.execute_batch(DDL)?;
    let now = crate::time::now_ms();

    for (id, name, description, default_productivity, color, label) in STARTER_CATEGORIES {
        tx.execute(
            "INSERT OR IGNORE INTO categories
                (id, name, description, default_productivity, color, is_productive,
                 productivity_bucket, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                id,
                name,
                description,
                default_productivity,
                color,
                label == Label::Productive,
                label.as_db(),
                now
            ],
        )?;
    }

    // Seed rules once, so a starter rule the user deleted stays deleted.
    let seeded: bool = tx
        .query_row(
            "SELECT EXISTS (SELECT 1 FROM settings WHERE key = 'starter_rules_seeded')",
            [],
            |row| row.get(0),
        )
        .unwrap_or(false);
    if !seeded {
        for (category, rule_type, pattern) in STARTER_RULES {
            tx.execute(
                "INSERT OR IGNORE INTO category_rules
                    (category_id, rule_type, pattern, priority, productivity_score, is_active, created_at)
                 SELECT id, ?2, ?3, ?4, NULL, 1, ?5 FROM categories WHERE name = ?1",
                params![category, rule_type, pattern, STARTER_RULE_PRIORITY, now],
            )?;
        }
        tx.execute(
            "INSERT OR REPLACE INTO settings (key, value, description, updated_at)
             VALUES ('starter_rules_seeded', '1', 'Starter category rules were added once', ?1)",
            params![now],
        )?;
    }

    tx.execute(
        "INSERT OR IGNORE INTO schema_version (version, applied_at) VALUES (?1, ?2)",
        params![BASE_SCHEMA_VERSION, now],
    )?;
    tx.commit()?;
    apply_migrations(conn)
}

/// Apply every step of `MIGRATIONS` that is not recorded in
/// `schema_version`, in order, each in its own transaction.
fn apply_migrations(conn: &mut Connection) -> rusqlite::Result<()> {
    for step in MIGRATIONS {
        let done: bool = conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM schema_version WHERE version = ?1)",
            [step.version],
            |row| row.get(0),
        )?;
        if done {
            continue;
        }
        let tx = conn.transaction()?;
        tx.execute_batch(step.sql)?;
        tx.execute(
            "INSERT INTO schema_version (version, applied_at) VALUES (?1, ?2)",
            params![step.version, crate::time::now_ms()],
        )?;
        tx.commit()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fresh() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        apply(&mut conn).unwrap();
        conn
    }

    fn columns(conn: &Connection, table: &str) -> Vec<String> {
        let mut stmt = conn
            .prepare(&format!("PRAGMA table_info({table})"))
            .unwrap();
        stmt.query_map([], |row| row.get::<_, String>(1))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }

    #[test]
    fn creates_every_table() {
        let conn = fresh();
        for table in [
            "app_events",
            "afk_sessions",
            "activitywatch_buckets",
            "activitywatch_events",
            "categories",
            "category_rules",
            "settings",
            "schema_version",
            "cm_planned_blocks",
            "cm_ics_sources",
            "cm_ics_events",
            "cm_day_notes",
        ] {
            let n: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
                    [table],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(n, 1, "missing table {table}");
        }
    }

    #[test]
    fn app_events_has_exactly_the_kept_columns() {
        let conn = fresh();
        assert_eq!(
            columns(&conn, "app_events"),
            [
                "id",
                "started_at",
                "ended_at",
                "app",
                "exe_path",
                "process_id",
                "window_title",
                "url",
                "domain",
                "category_id",
                "productivity_score",
                "is_idle",
                "meta",
                "created_at"
            ]
        );
    }

    #[test]
    fn apply_is_idempotent() {
        let mut conn = fresh();
        apply(&mut conn).unwrap();
        apply(&mut conn).unwrap();
        let cats: i64 = conn
            .query_row("SELECT COUNT(*) FROM categories", [], |r| r.get(0))
            .unwrap();
        assert_eq!(cats, 18);
        let rules: i64 = conn
            .query_row("SELECT COUNT(*) FROM category_rules", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rules as usize, STARTER_RULES.len());
        let version: i64 = conn
            .query_row("SELECT MAX(version) FROM schema_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, SCHEMA_VERSION);
    }

    #[test]
    fn starter_categories_keep_fixed_ids() {
        let conn = fresh();
        let get = |id: i64| -> String {
            conn.query_row("SELECT name FROM categories WHERE id = ?1", [id], |r| {
                r.get(0)
            })
            .unwrap()
        };
        assert_eq!(get(1), "Development");
        assert_eq!(get(6), "Communication");
        assert_eq!(get(9), "Video");
        assert_eq!(get(18), "Idle");
    }

    #[test]
    fn every_starter_rule_points_at_a_starter_category() {
        let names: Vec<&str> = STARTER_CATEGORIES.iter().map(|c| c.1).collect();
        for (category, rule_type, pattern) in STARTER_RULES {
            assert!(names.contains(category), "{category}");
            assert!(*rule_type == "app" || *rule_type == "domain");
            assert_eq!(pattern.to_lowercase(), *pattern);
        }
        assert!((60..=110).contains(&STARTER_RULES.len()));
    }

    #[test]
    fn deleted_starter_rule_is_not_reseeded() {
        let mut conn = fresh();
        conn.execute(
            "DELETE FROM category_rules WHERE pattern = 'youtube.com'",
            [],
        )
        .unwrap();
        apply(&mut conn).unwrap();
        let n: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM category_rules WHERE pattern = 'youtube.com'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 0);
    }

    #[test]
    fn a_version_1_database_is_upgraded_in_order() {
        let mut conn = Connection::open_in_memory().unwrap();
        // A database written before the migration steps existed.
        conn.execute_batch(DDL).unwrap();
        conn.execute(
            "INSERT INTO schema_version (version, applied_at) VALUES (1, 0)",
            [],
        )
        .unwrap();
        apply(&mut conn).unwrap();
        let versions: Vec<i64> = conn
            .prepare("SELECT version FROM schema_version ORDER BY version")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        let mut expected = vec![1];
        expected.extend(MIGRATIONS.iter().map(|m| m.version));
        assert_eq!(versions, expected);
        assert!(columns(&conn, "cm_planned_blocks").contains(&"recurrence".to_string()));
    }

    #[test]
    fn migration_versions_increase() {
        let mut last = BASE_SCHEMA_VERSION;
        for m in MIGRATIONS {
            assert!(m.version > last);
            last = m.version;
        }
    }

    #[test]
    fn label_scores_and_spellings() {
        assert_eq!(Label::Productive.score(), 1.0);
        assert_eq!(Label::Neutral.score(), 0.5);
        assert_eq!(Label::Distracting.score(), 0.0);
        assert_eq!(Label::from_db("distracting"), Label::Distracting);
        assert_eq!(Label::from_db("distractive"), Label::Distracting);
        assert_eq!(Label::from_db("whatever"), Label::Neutral);
    }
}
