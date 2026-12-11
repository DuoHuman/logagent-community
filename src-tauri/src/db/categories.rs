//! Category lookup at write time: application, window or domain -> category.
//!
//! Matching is deliberately simple:
//! * `app` rule: the lowercase application name (or executable file name)
//!   without `.exe` / `.app` equals the pattern;
//! * `exe` rule: the executable file name (from the executable path) without
//!   `.exe` / `.app` equals the pattern;
//! * `window_title` rule: the window title contains the pattern, ignoring
//!   case;
//! * `domain` rule: the domain equals the pattern or is a subdomain of it.
//!
//! The highest priority wins; on a tie the more specific kind wins
//! (domain > window title > exe > app: a site inside a browser is more
//! specific than the browser), then the longer pattern wins.

use super::schema::Label;
use super::Database;
use rusqlite::params;
use std::collections::HashMap;

/// Priority given to rules the user creates; starter rules use
/// `schema::STARTER_RULE_PRIORITY`.
pub const USER_RULE_PRIORITY: i64 = 100;

pub const RULE_APP: &str = "app";
pub const RULE_EXE: &str = "exe";
pub const RULE_TITLE: &str = "window_title";
pub const RULE_DOMAIN: &str = "domain";
/// Every rule kind the matcher understands.
pub const RULE_TYPES: [&str; 4] = [RULE_APP, RULE_EXE, RULE_TITLE, RULE_DOMAIN];

/// Tie-break rank of a rule kind: higher is more specific.
fn specificity(rule_type: &str) -> u8 {
    match rule_type {
        RULE_DOMAIN => 4,
        RULE_TITLE => 3,
        RULE_EXE => 2,
        _ => 1,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Rule {
    pub category_id: i64,
    pub rule_type: String,
    pub pattern: String,
    pub priority: i64,
}

/// Result of a lookup.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Classification {
    pub category_id: Option<i64>,
    pub productivity_score: f64,
}

impl Classification {
    pub fn uncategorized() -> Self {
        Self {
            category_id: None,
            productivity_score: Label::Neutral.score(),
        }
    }
}

/// In-memory copy of the active rules and category labels.
#[derive(Debug, Clone, Default)]
pub struct RuleSet {
    rules: Vec<Rule>,
    labels: HashMap<i64, Label>,
}

/// `Chrome.EXE` -> `chrome`, `/usr/bin/Code` -> `code`.
pub fn app_key(value: &str) -> String {
    let lower = value.trim().to_lowercase().replace('\\', "/");
    let base = lower.rsplit('/').next().unwrap_or(&lower).to_string();
    let base = base.strip_suffix(".exe").unwrap_or(&base);
    let base = base.strip_suffix(".app").unwrap_or(base);
    base.to_string()
}

pub fn domain_matches(domain: &str, pattern: &str) -> bool {
    let domain = domain.trim().trim_end_matches('.').to_lowercase();
    let pattern = pattern.trim().trim_start_matches("*.").to_lowercase();
    !pattern.is_empty() && (domain == pattern || domain.ends_with(&format!(".{pattern}")))
}

impl RuleSet {
    pub fn new(rules: Vec<Rule>, labels: HashMap<i64, Label>) -> Self {
        Self { rules, labels }
    }

    pub fn load(db: &Database) -> rusqlite::Result<Self> {
        Self::load_from(&db.conn())
    }

    pub fn len(&self) -> usize {
        self.rules.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    /// Classify without a window title (title rules never match).
    pub fn classify(
        &self,
        app: &str,
        exe_path: Option<&str>,
        domain: Option<&str>,
    ) -> Classification {
        self.classify_window(app, exe_path, None, domain)
    }

    /// True when a `domain` rule matches `domain`.
    pub fn has_domain_rule(&self, domain: &str) -> bool {
        self.rules
            .iter()
            .any(|r| r.rule_type == RULE_DOMAIN && domain_matches(domain, &r.pattern))
    }

    pub fn classify_window(
        &self,
        app: &str,
        exe_path: Option<&str>,
        title: Option<&str>,
        domain: Option<&str>,
    ) -> Classification {
        let app_k = app_key(app);
        let exe_k = exe_path.map(app_key);
        let title_l = title.map(str::to_lowercase);
        let best = self
            .rules
            .iter()
            .filter(|rule| match rule.rule_type.as_str() {
                RULE_APP => {
                    let p = rule.pattern.trim().to_lowercase();
                    !p.is_empty() && (app_k == p || exe_k.as_deref() == Some(p.as_str()))
                }
                RULE_EXE => {
                    let p = app_key(&rule.pattern);
                    !p.is_empty() && exe_k.as_deref() == Some(p.as_str())
                }
                RULE_TITLE => {
                    let p = rule.pattern.trim().to_lowercase();
                    !p.is_empty() && title_l.as_deref().is_some_and(|t| t.contains(&p))
                }
                RULE_DOMAIN => domain
                    .map(|d| domain_matches(d, &rule.pattern))
                    .unwrap_or(false),
                _ => false,
            })
            .max_by_key(|rule| {
                (
                    rule.priority,
                    specificity(&rule.rule_type),
                    rule.pattern.len(),
                )
            });
        match best {
            Some(rule) => Classification {
                category_id: Some(rule.category_id),
                productivity_score: self
                    .labels
                    .get(&rule.category_id)
                    .copied()
                    .unwrap_or(Label::Neutral)
                    .score(),
            },
            None => Classification::uncategorized(),
        }
    }
}

impl Database {
    /// Add a user rule (`app` or `domain`) without reclassifying history.
    /// Returns the id of the new rule, or of the identical rule that exists.
    pub fn add_category_rule(
        &self,
        category_id: i64,
        rule_type: &str,
        pattern: &str,
    ) -> rusqlite::Result<i64> {
        let conn = self.conn();
        insert_user_rule(
            &conn,
            category_id,
            rule_type,
            &pattern.trim().to_lowercase(),
        )
    }
}

/// Insert a user rule. `process_name` / `window_title_pattern` are filled
/// the way the full LogAgent expects for `app` / `window_title` rules.
pub(crate) fn insert_user_rule(
    conn: &rusqlite::Connection,
    category_id: i64,
    rule_type: &str,
    pattern: &str,
) -> rusqlite::Result<i64> {
    let process_name = (rule_type == RULE_APP).then_some(pattern);
    let title_pattern = (rule_type == RULE_TITLE).then_some(pattern);
    let inserted = conn.execute(
        "INSERT OR IGNORE INTO category_rules
            (category_id, rule_type, pattern, process_name, window_title_pattern,
             priority, productivity_score, is_active, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, 1, ?7)",
        params![
            category_id,
            rule_type,
            pattern,
            process_name,
            title_pattern,
            USER_RULE_PRIORITY,
            crate::time::now_ms()
        ],
    )?;
    if inserted == 1 {
        return Ok(conn.last_insert_rowid());
    }
    // The same rule exists already: make sure it is active and return it.
    let id: i64 = conn.query_row(
        "SELECT id FROM category_rules
         WHERE category_id = ?1 AND rule_type = ?2 AND pattern = ?3
           AND COALESCE(process_name, '') = COALESCE(?4, '')
           AND COALESCE(window_title_pattern, '') = COALESCE(?5, '')
         ORDER BY priority DESC LIMIT 1",
        params![category_id, rule_type, pattern, process_name, title_pattern],
        |r| r.get(0),
    )?;
    conn.execute(
        "UPDATE category_rules SET is_active = 1 WHERE id = ?1",
        [id],
    )?;
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seeded() -> (Database, RuleSet) {
        let db = Database::open_in_memory().unwrap();
        let rules = RuleSet::load(&db).unwrap();
        (db, rules)
    }

    #[test]
    fn app_key_normalizes_case_path_and_extension() {
        assert_eq!(app_key("Chrome.EXE"), "chrome");
        assert_eq!(
            app_key(r"C:\Program Files\Microsoft VS Code\Code.exe"),
            "code"
        );
        assert_eq!(app_key("/Applications/Figma.app"), "figma");
    }

    #[test]
    fn starter_rules_classify_obvious_apps() {
        let (_db, rules) = seeded();
        assert!(!rules.is_empty());
        let c = rules.classify("Code.exe", None, None);
        assert_eq!(c.category_id, Some(1));
        assert_eq!(c.productivity_score, 1.0);
        let c = rules.classify("slack.exe", None, None);
        assert_eq!(c.category_id, Some(6));
        assert_eq!(c.productivity_score, 0.5);
    }

    #[test]
    fn exe_path_is_used_when_app_name_is_generic() {
        let (_db, rules) = seeded();
        let c = rules.classify("Application", Some(r"C:\Tools\WindowsTerminal.exe"), None);
        assert_eq!(c.category_id, Some(1));
    }

    #[test]
    fn domain_beats_the_browser_and_matches_subdomains() {
        let (_db, rules) = seeded();
        let c = rules.classify("chrome.exe", None, Some("www.youtube.com"));
        assert_eq!(c.category_id, Some(9));
        assert_eq!(c.productivity_score, 0.0);
        let c = rules.classify("chrome.exe", None, Some("example.org"));
        assert_eq!(c.category_id, Some(8));
        // "notyoutube.com" is not a subdomain of youtube.com
        let c = rules.classify("unknownapp", None, Some("notyoutube.com"));
        assert_eq!(c, Classification::uncategorized());
    }

    #[test]
    fn unknown_app_is_uncategorized_and_neutral() {
        let (_db, rules) = seeded();
        let c = rules.classify("someapp.exe", None, None);
        assert_eq!(c.category_id, None);
        assert_eq!(c.productivity_score, 0.5);
    }

    #[test]
    fn user_rule_overrides_starter_rule() {
        let (db, _) = seeded();
        // The user says YouTube is learning for them.
        db.add_category_rule(5, "domain", "YouTube.com").unwrap();
        let rules = RuleSet::load(&db).unwrap();
        let c = rules.classify("firefox", None, Some("youtube.com"));
        assert_eq!(c.category_id, Some(5));
        assert_eq!(c.productivity_score, 1.0);
    }

    #[test]
    fn adding_the_same_rule_twice_returns_the_same_id() {
        let (db, _) = seeded();
        let a = db.add_category_rule(5, "domain", "example.org").unwrap();
        let b = db.add_category_rule(5, "domain", "example.org").unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn exe_and_title_rules() {
        let rules = RuleSet::new(
            vec![
                Rule {
                    category_id: 3,
                    rule_type: RULE_TITLE.into(),
                    pattern: "Отчёт".into(),
                    priority: 100,
                },
                Rule {
                    category_id: 1,
                    rule_type: RULE_EXE.into(),
                    pattern: "Tool.exe".into(),
                    priority: 100,
                },
            ],
            HashMap::new(),
        );
        let c = rules.classify_window("host", Some(r"C:\x\tool.exe"), None, None);
        assert_eq!(c.category_id, Some(1));
        // The exe rule does not look at the application name.
        assert_eq!(rules.classify("tool", None, None).category_id, None);
        // Title beats exe on equal priority; case is ignored (also Cyrillic).
        let c = rules.classify_window("host", Some("tool.exe"), Some("ОТЧЁТ за май"), None);
        assert_eq!(c.category_id, Some(3));
    }

    #[test]
    fn inactive_rules_are_ignored() {
        let (db, _) = seeded();
        db.conn()
            .execute(
                "UPDATE category_rules SET is_active = 0 WHERE pattern = 'slack'",
                [],
            )
            .unwrap();
        let rules = RuleSet::load(&db).unwrap();
        assert_eq!(rules.classify("slack", None, None).category_id, None);
    }
}
