//! Managing categories and rules from the UI, and re-applying rules to
//! activity that is already stored.
//!
//! There is no automatic categorization: an application or site gets a
//! category only from a starter rule or from a rule the user made.
//!
//! Reclassification is plain: after a rule changes, every stored event that
//! the old or the new rule could match is classified again with the current
//! rule set, and rows whose category or score changed are updated.

use super::activity::{events_with_live, label_name, LiveSnapshot};
use super::categories::{
    app_key, insert_user_rule, RuleSet, RULE_APP, RULE_DOMAIN, RULE_EXE, RULE_TITLE, RULE_TYPES,
    USER_RULE_PRIORITY,
};
use super::schema::{Label, STARTER_CATEGORIES, STARTER_RULE_PRIORITY};
use super::Database;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub type DataResult<T> = Result<T, String>;

pub(crate) fn sql(err: rusqlite::Error) -> String {
    err.to_string()
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CategoryDto {
    pub id: i64,
    pub name: String,
    pub description: Option<String>,
    pub color: String,
    /// `productive` | `neutral` | `distractive`
    pub label: String,
    /// One of the 18 built-in categories (cannot be deleted).
    pub is_starter: bool,
    pub rule_count: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RuleDto {
    pub id: i64,
    pub category_id: i64,
    /// `app` | `exe` | `window_title` | `domain`
    pub rule_type: String,
    pub pattern: String,
    pub priority: i64,
    pub is_active: bool,
    /// Came with the app (lower priority than the user's own rules).
    pub is_starter: bool,
}

/// Fields to change on a category; `None` keeps the current value.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct CategoryPatch {
    pub name: Option<String>,
    pub color: Option<String>,
    pub label: Option<String>,
    pub description: Option<String>,
}

/// Fields to change on a rule; `None` keeps the current value.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct RulePatch {
    pub category_id: Option<i64>,
    pub rule_type: Option<String>,
    pub pattern: Option<String>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RuleChange {
    pub rule: Option<RuleDto>,
    /// Stored events whose category changed.
    pub reclassified: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct UncategorizedItem {
    /// `app` | `domain`
    pub kind: String,
    /// Normalized key to pass to `assign_category`.
    pub key: String,
    /// The application name or domain as recorded (most used spelling).
    pub display: String,
    pub duration_ms: i64,
    pub event_count: i64,
}

fn is_starter_category(id: i64) -> bool {
    STARTER_CATEGORIES.iter().any(|c| c.0 == id)
}

fn parse_label(value: &str) -> DataResult<Label> {
    match value.trim().to_ascii_lowercase().as_str() {
        "productive" => Ok(Label::Productive),
        "neutral" => Ok(Label::Neutral),
        "distractive" | "distracting" => Ok(Label::Distracting),
        other => Err(format!(
            "unknown label '{other}', expected productive, neutral or distractive"
        )),
    }
}

fn check_color(value: &str) -> DataResult<String> {
    let v = value.trim();
    let ok = v.len() == 7 && v.starts_with('#') && v[1..].chars().all(|c| c.is_ascii_hexdigit());
    if ok {
        Ok(v.to_uppercase())
    } else {
        Err(format!("invalid color '{value}', expected #RRGGBB"))
    }
}

/// Coarse `default_productivity` (-1..1 scale of the categories table) for
/// a label.
fn default_productivity(label: Label) -> f64 {
    match label {
        Label::Productive => 1.0,
        Label::Neutral => 0.0,
        Label::Distracting => -1.0,
    }
}

/// Normalize a rule pattern for its kind.
pub fn normalize_pattern(rule_type: &str, pattern: &str) -> DataResult<String> {
    let p = pattern.trim();
    let out = match rule_type {
        RULE_APP | RULE_EXE => app_key(p),
        RULE_TITLE => p.to_string(),
        RULE_DOMAIN => {
            let lower = p.to_lowercase();
            let no_scheme = lower
                .split_once("://")
                .map(|(_, rest)| rest.to_string())
                .unwrap_or(lower);
            let host = no_scheme
                .split(['/', '?', '#'])
                .next()
                .unwrap_or("")
                .trim_start_matches("*.")
                .trim_end_matches('.');
            let host = host.rsplit('@').next().unwrap_or(host);
            let host = host.split(':').next().unwrap_or(host);
            host.strip_prefix("www.").unwrap_or(host).to_string()
        }
        other => {
            return Err(format!(
                "unknown rule type '{other}', expected one of {}",
                RULE_TYPES.join(", ")
            ))
        }
    };
    if out.is_empty() {
        return Err("rule pattern is empty".into());
    }
    Ok(out)
}

/// Key used for a domain in the uncategorized list and for new rules.
fn domain_key(domain: &str) -> String {
    let d = domain.trim().trim_end_matches('.').to_lowercase();
    d.strip_prefix("www.").map(str::to_string).unwrap_or(d)
}

fn read_category(conn: &Connection, id: i64) -> rusqlite::Result<Option<CategoryDto>> {
    conn.query_row(
        "SELECT c.id, c.name, c.description, c.color, c.productivity_bucket,
                (SELECT COUNT(*) FROM category_rules r WHERE r.category_id = c.id)
         FROM categories c WHERE c.id = ?1",
        [id],
        category_from_row,
    )
    .optional()
}

fn category_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<CategoryDto> {
    let id: i64 = r.get(0)?;
    Ok(CategoryDto {
        id,
        name: r.get(1)?,
        description: r.get(2)?,
        color: r.get(3)?,
        label: Label::from_db(&r.get::<_, String>(4)?).as_db().to_string(),
        is_starter: is_starter_category(id),
        rule_count: r.get(5)?,
    })
}

fn rule_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<RuleDto> {
    let priority: i64 = r.get(4)?;
    Ok(RuleDto {
        id: r.get(0)?,
        category_id: r.get(1)?,
        rule_type: r.get(2)?,
        pattern: r.get(3)?,
        priority,
        is_active: r.get(5)?,
        is_starter: priority <= STARTER_RULE_PRIORITY,
    })
}

const RULE_COLUMNS: &str = "id, category_id, rule_type, pattern, priority, is_active";

fn read_rule(conn: &Connection, id: i64) -> rusqlite::Result<Option<RuleDto>> {
    conn.query_row(
        &format!("SELECT {RULE_COLUMNS} FROM category_rules WHERE id = ?1"),
        [id],
        rule_from_row,
    )
    .optional()
}

fn category_exists(conn: &Connection, id: i64) -> DataResult<()> {
    let found: bool = conn
        .query_row(
            "SELECT EXISTS (SELECT 1 FROM categories WHERE id = ?1)",
            [id],
            |r| r.get(0),
        )
        .map_err(sql)?;
    if found {
        Ok(())
    } else {
        Err(format!("category {id} does not exist"))
    }
}

/// Category names are unique ignoring case.
fn name_taken(conn: &Connection, name: &str, except: i64) -> DataResult<()> {
    let taken: bool = conn
        .query_row(
            "SELECT EXISTS (SELECT 1 FROM categories WHERE name = ?1 COLLATE NOCASE AND id <> ?2)",
            params![name, except],
            |r| r.get(0),
        )
        .map_err(sql)?;
    if taken {
        Err(format!("a category named '{name}' already exists"))
    } else {
        Ok(())
    }
}

fn name_error(err: rusqlite::Error, name: &str) -> String {
    if let rusqlite::Error::SqliteFailure(e, _) = &err {
        if e.code == rusqlite::ErrorCode::ConstraintViolation {
            return format!("a category named '{name}' already exists");
        }
    }
    sql(err)
}

/// Which stored events a reclassification looks at.
#[derive(Debug, Clone)]
enum Scope {
    /// Events the given (rule_type, pattern) pairs could match.
    Patterns(Vec<(String, String)>),
    /// Events currently in this category.
    Category(i64),
}

/// SQL condition (with its parameters) that selects candidate events for a
/// rule. It may select more rows than the rule matches; never fewer.
fn candidate_condition(rule_type: &str, pattern: &str) -> Option<(String, Vec<String>)> {
    if !pattern.is_ascii() {
        // SQLite's lower()/LIKE only fold ASCII; scan every row instead.
        return None;
    }
    let p = pattern.to_ascii_lowercase();
    match rule_type {
        RULE_APP => Some((
            "(lower(app) LIKE ? OR lower(COALESCE(exe_path, '')) LIKE ?)".into(),
            vec![format!("%{p}%"), format!("%{p}%")],
        )),
        RULE_EXE => Some((
            "lower(COALESCE(exe_path, '')) LIKE ?".into(),
            vec![format!("%{p}%")],
        )),
        RULE_TITLE => Some((
            "lower(COALESCE(window_title, '')) LIKE ?".into(),
            vec![format!("%{p}%")],
        )),
        RULE_DOMAIN => Some((
            "lower(COALESCE(domain, '')) LIKE ?".into(),
            vec![format!("%{p}%")],
        )),
        _ => None,
    }
}

/// Classify the events in `scope` again with the current rules; returns
/// how many rows changed.
fn reclassify(conn: &mut Connection, scope: Scope) -> rusqlite::Result<usize> {
    let rules = RuleSet::load_from(conn)?;
    let (condition, args): (String, Vec<rusqlite::types::Value>) = match &scope {
        Scope::Category(id) => ("category_id = ?".into(), vec![(*id).into()]),
        Scope::Patterns(pairs) => {
            let mut parts = Vec::new();
            let mut args = Vec::new();
            let mut full_scan = false;
            for (rule_type, pattern) in pairs {
                match candidate_condition(rule_type, pattern) {
                    Some((cond, values)) => {
                        parts.push(cond);
                        args.extend(values.into_iter().map(Into::into));
                    }
                    None => full_scan = true,
                }
            }
            if full_scan || parts.is_empty() {
                ("1 = 1".into(), Vec::new())
            } else {
                (format!("({})", parts.join(" OR ")), args)
            }
        }
    };

    type Key = (String, Option<String>, Option<String>, Option<String>);
    let rows: Vec<(i64, Key, Option<i64>, f64)> = {
        let mut stmt = conn.prepare(&format!(
            "SELECT id, app, exe_path, window_title, domain, category_id, productivity_score
             FROM app_events WHERE {condition}"
        ))?;
        let mapped = stmt.query_map(rusqlite::params_from_iter(args.iter()), |r| {
            Ok((
                r.get(0)?,
                (r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?),
                r.get(5)?,
                r.get(6)?,
            ))
        })?;
        mapped.collect::<rusqlite::Result<_>>()?
    };

    let mut cache: HashMap<Key, (Option<i64>, f64)> = HashMap::new();
    let tx = conn.transaction()?;
    let mut changed = 0;
    {
        let mut update = tx.prepare(
            "UPDATE app_events SET category_id = ?2, productivity_score = ?3 WHERE id = ?1",
        )?;
        for (id, key, old_cat, old_score) in rows {
            let (cat, score) = *cache.entry(key.clone()).or_insert_with(|| {
                let c = rules.classify_window(
                    &key.0,
                    key.1.as_deref(),
                    key.2.as_deref(),
                    key.3.as_deref(),
                );
                (c.category_id, c.productivity_score)
            });
            if cat != old_cat || (score - old_score).abs() > f64::EPSILON {
                update.execute(params![id, cat, score])?;
                changed += 1;
            }
        }
    }
    tx.commit()?;
    Ok(changed)
}

impl RuleSet {
    /// Load the active rules through an already locked connection.
    pub fn load_from(conn: &Connection) -> rusqlite::Result<Self> {
        let mut stmt = conn.prepare(
            "SELECT category_id, rule_type, pattern, priority FROM category_rules
             WHERE is_active = 1 AND rule_type IN ('app', 'exe', 'window_title', 'domain')",
        )?;
        let rules = stmt
            .query_map([], |row| {
                Ok(super::categories::Rule {
                    category_id: row.get(0)?,
                    rule_type: row.get(1)?,
                    pattern: row.get(2)?,
                    priority: row.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut stmt = conn.prepare("SELECT id, productivity_bucket FROM categories")?;
        let labels = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    Label::from_db(&row.get::<_, String>(1)?),
                ))
            })?
            .collect::<rusqlite::Result<HashMap<_, _>>>()?;
        Ok(Self::new(rules, labels))
    }
}

impl Database {
    pub fn list_categories(&self) -> DataResult<Vec<CategoryDto>> {
        let conn = self.conn();
        let mut stmt = conn
            .prepare(
                "SELECT c.id, c.name, c.description, c.color, c.productivity_bucket,
                        (SELECT COUNT(*) FROM category_rules r WHERE r.category_id = c.id)
                 FROM categories c ORDER BY c.name COLLATE NOCASE",
            )
            .map_err(sql)?;
        let rows = stmt.query_map([], category_from_row).map_err(sql)?;
        rows.collect::<rusqlite::Result<_>>().map_err(sql)
    }

    pub fn create_category(
        &self,
        name: &str,
        color: &str,
        label: &str,
        description: Option<&str>,
    ) -> DataResult<CategoryDto> {
        let name = name.trim();
        if name.is_empty() {
            return Err("category name is empty".into());
        }
        let color = check_color(color)?;
        let label = parse_label(label)?;
        let conn = self.conn();
        name_taken(&conn, name, -1)?;
        conn.execute(
            "INSERT INTO categories
                (name, description, default_productivity, color, is_productive,
                 productivity_bucket, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                name,
                description.map(str::trim).filter(|d| !d.is_empty()),
                default_productivity(label),
                color,
                label == Label::Productive,
                label.as_db(),
                crate::time::now_ms()
            ],
        )
        .map_err(|e| name_error(e, name))?;
        let id = conn.last_insert_rowid();
        read_category(&conn, id)
            .map_err(sql)?
            .ok_or_else(|| "category vanished".into())
    }

    /// Rename, recolor, relabel or redescribe a category. A new label also
    /// updates the score of the category's stored events.
    pub fn update_category(&self, id: i64, patch: &CategoryPatch) -> DataResult<CategoryDto> {
        let mut conn = self.conn();
        let current = read_category(&conn, id)
            .map_err(sql)?
            .ok_or_else(|| format!("category {id} does not exist"))?;
        let name = match &patch.name {
            Some(n) if n.trim().is_empty() => return Err("category name is empty".into()),
            Some(n) => n.trim().to_string(),
            None => current.name.clone(),
        };
        let color = match &patch.color {
            Some(c) => check_color(c)?,
            None => current.color.clone(),
        };
        let label = match &patch.label {
            Some(l) => parse_label(l)?,
            None => Label::from_db(&current.label),
        };
        name_taken(&conn, &name, id)?;
        let description = match &patch.description {
            Some(d) => Some(d.trim().to_string()).filter(|d| !d.is_empty()),
            None => current.description.clone(),
        };
        let tx = conn.transaction().map_err(sql)?;
        tx.execute(
            "UPDATE categories SET name = ?2, color = ?3, description = ?4,
                    productivity_bucket = ?5, is_productive = ?6
             WHERE id = ?1",
            params![
                id,
                name,
                color,
                description,
                label.as_db(),
                label == Label::Productive
            ],
        )
        .map_err(|e| name_error(e, &name))?;
        if label != Label::from_db(&current.label) {
            tx.execute(
                "UPDATE categories SET default_productivity = ?2 WHERE id = ?1",
                params![id, default_productivity(label)],
            )
            .map_err(sql)?;
            tx.execute(
                "UPDATE app_events SET productivity_score = ?2 WHERE category_id = ?1",
                params![id, label.score()],
            )
            .map_err(sql)?;
        }
        tx.commit().map_err(sql)?;
        read_category(&conn, id)
            .map_err(sql)?
            .ok_or_else(|| "category vanished".into())
    }

    /// Delete a user category, its rules, and its link from planned blocks;
    /// its events are classified again. Returns how many events changed.
    /// The 18 starter categories cannot be deleted (their ids are fixed).
    pub fn delete_category(&self, id: i64) -> DataResult<usize> {
        if is_starter_category(id) {
            return Err(
                "built-in categories cannot be deleted; rename or recolor them instead".into(),
            );
        }
        let mut conn = self.conn();
        category_exists(&conn, id)?;
        {
            let tx = conn.transaction().map_err(sql)?;
            tx.execute("DELETE FROM category_rules WHERE category_id = ?1", [id])
                .map_err(sql)?;
            tx.execute(
                "UPDATE cm_planned_blocks SET category_id = NULL WHERE category_id = ?1",
                [id],
            )
            .map_err(sql)?;
            tx.execute("DELETE FROM categories WHERE id = ?1", [id])
                .map_err(sql)?;
            tx.commit().map_err(sql)?;
        }
        reclassify(&mut conn, Scope::Category(id)).map_err(sql)
    }

    /// Rules, optionally of one category; user rules first.
    pub fn list_rules(&self, category_id: Option<i64>) -> DataResult<Vec<RuleDto>> {
        let conn = self.conn();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {RULE_COLUMNS} FROM category_rules
                 WHERE (?1 IS NULL OR category_id = ?1)
                 ORDER BY priority DESC, rule_type, pattern"
            ))
            .map_err(sql)?;
        let rows = stmt.query_map([category_id], rule_from_row).map_err(sql)?;
        rows.collect::<rusqlite::Result<_>>().map_err(sql)
    }

    /// Add a user rule and apply it to stored events.
    pub fn create_rule(
        &self,
        category_id: i64,
        rule_type: &str,
        pattern: &str,
    ) -> DataResult<RuleChange> {
        let pattern = normalize_pattern(rule_type, pattern)?;
        let mut conn = self.conn();
        category_exists(&conn, category_id)?;
        let id = insert_user_rule(&conn, category_id, rule_type, &pattern).map_err(sql)?;
        let reclassified = reclassify(
            &mut conn,
            Scope::Patterns(vec![(rule_type.to_string(), pattern)]),
        )
        .map_err(sql)?;
        Ok(RuleChange {
            rule: read_rule(&conn, id).map_err(sql)?,
            reclassified,
        })
    }

    /// Change a rule (category, kind, pattern, on/off) and apply the change
    /// to stored events.
    pub fn update_rule(&self, id: i64, patch: &RulePatch) -> DataResult<RuleChange> {
        let mut conn = self.conn();
        let old = read_rule(&conn, id)
            .map_err(sql)?
            .ok_or_else(|| format!("rule {id} does not exist"))?;
        let rule_type = patch.rule_type.clone().unwrap_or(old.rule_type.clone());
        let pattern = match &patch.pattern {
            Some(p) => normalize_pattern(&rule_type, p)?,
            None => normalize_pattern(&rule_type, &old.pattern)?,
        };
        let category_id = patch.category_id.unwrap_or(old.category_id);
        category_exists(&conn, category_id)?;
        let is_active = patch.is_active.unwrap_or(old.is_active);
        let process_name = (rule_type == RULE_APP).then_some(pattern.as_str());
        let title_pattern = (rule_type == RULE_TITLE).then_some(pattern.as_str());
        conn.execute(
            "UPDATE category_rules
             SET category_id = ?2, rule_type = ?3, pattern = ?4, is_active = ?5,
                 process_name = ?6, window_title_pattern = ?7
             WHERE id = ?1",
            params![
                id,
                category_id,
                rule_type,
                pattern,
                is_active,
                process_name,
                title_pattern
            ],
        )
        .map_err(|e| match &e {
            rusqlite::Error::SqliteFailure(f, _)
                if f.code == rusqlite::ErrorCode::ConstraintViolation =>
            {
                "an identical rule already exists".to_string()
            }
            _ => sql(e),
        })?;
        let reclassified = reclassify(
            &mut conn,
            Scope::Patterns(vec![(old.rule_type, old.pattern), (rule_type, pattern)]),
        )
        .map_err(sql)?;
        Ok(RuleChange {
            rule: read_rule(&conn, id).map_err(sql)?,
            reclassified,
        })
    }

    /// Delete a rule (starter rules too; they are not added back) and
    /// apply the change to stored events.
    pub fn delete_rule(&self, id: i64) -> DataResult<RuleChange> {
        let mut conn = self.conn();
        let old = read_rule(&conn, id)
            .map_err(sql)?
            .ok_or_else(|| format!("rule {id} does not exist"))?;
        conn.execute("DELETE FROM category_rules WHERE id = ?1", [id])
            .map_err(sql)?;
        let reclassified = reclassify(
            &mut conn,
            Scope::Patterns(vec![(old.rule_type, old.pattern)]),
        )
        .map_err(sql)?;
        Ok(RuleChange {
            rule: None,
            reclassified,
        })
    }

    /// Put an application (`kind = "app"`) or a site (`kind = "domain"`)
    /// into a category: replaces the user's earlier rule for the same key,
    /// adds a user rule and applies it to stored events.
    pub fn assign_category(
        &self,
        kind: &str,
        key: &str,
        category_id: i64,
    ) -> DataResult<RuleChange> {
        let rule_type = match kind {
            "app" => RULE_APP,
            "domain" => RULE_DOMAIN,
            other => return Err(format!("unknown kind '{other}', expected app or domain")),
        };
        let pattern = normalize_pattern(rule_type, key)?;
        let mut conn = self.conn();
        category_exists(&conn, category_id)?;
        conn.execute(
            "DELETE FROM category_rules
             WHERE rule_type = ?1 AND pattern = ?2 AND priority >= ?3 AND category_id <> ?4",
            params![rule_type, pattern, USER_RULE_PRIORITY, category_id],
        )
        .map_err(sql)?;
        let id = insert_user_rule(&conn, category_id, rule_type, &pattern).map_err(sql)?;
        let reclassified = reclassify(
            &mut conn,
            Scope::Patterns(vec![(rule_type.to_string(), pattern)]),
        )
        .map_err(sql)?;
        Ok(RuleChange {
            rule: read_rule(&conn, id).map_err(sql)?,
            reclassified,
        })
    }

    /// Applications with no category, and sites no `domain` rule covers
    /// (a browser rule may still give them a category), with time in
    /// `[start, end)`, longest first.
    pub fn list_uncategorized(
        &self,
        live: Option<&LiveSnapshot>,
        start: i64,
        end: i64,
    ) -> DataResult<Vec<UncategorizedItem>> {
        let conn = self.conn();
        let rules = RuleSet::load_from(&conn).map_err(sql)?;
        let events = events_with_live(&conn, live, start, end).map_err(sql)?;
        // key -> (ms, count, spelling -> ms)
        type Acc = (i64, i64, HashMap<String, i64>);
        let mut apps: HashMap<String, Acc> = HashMap::new();
        let mut domains: HashMap<String, Acc> = HashMap::new();
        let bump = |map: &mut HashMap<String, Acc>, key: String, display: &str, ms: i64| {
            let e = map.entry(key).or_default();
            e.0 += ms;
            e.1 += 1;
            *e.2.entry(display.to_string()).or_default() += ms;
        };
        for ev in &events {
            let ms = ev.duration();
            if ev.category_id.is_none() {
                let key = app_key(&ev.app);
                if !key.is_empty() {
                    bump(&mut apps, key, &ev.app, ms);
                }
            }
            if let Some(d) = ev.domain.as_deref().filter(|d| !d.trim().is_empty()) {
                if !rules.has_domain_rule(d) {
                    bump(&mut domains, domain_key(d), d, ms);
                }
            }
        }
        let mut out = Vec::new();
        for (kind, map) in [("app", apps), ("domain", domains)] {
            for (key, (ms, count, spellings)) in map {
                let display = spellings
                    .into_iter()
                    .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
                    .map(|(s, _)| s)
                    .unwrap_or_else(|| key.clone());
                out.push(UncategorizedItem {
                    kind: kind.to_string(),
                    key,
                    display,
                    duration_ms: ms,
                    event_count: count,
                });
            }
        }
        out.sort_by(|a, b| {
            b.duration_ms
                .cmp(&a.duration_ms)
                .then_with(|| a.key.cmp(&b.key))
        });
        Ok(out)
    }
}

/// Label name of a category id for output (`uncategorized` for `None`).
pub fn label_of(
    map: &HashMap<i64, super::activity::CategoryInfo>,
    id: Option<i64>,
) -> &'static str {
    label_name(id.and_then(|i| map.get(&i)).map(|c| c.label))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::activity::testing::add;

    fn cat_of(db: &Database, app: &str) -> Vec<Option<i64>> {
        db.conn()
            .prepare("SELECT category_id FROM app_events WHERE lower(app) = lower(?1) ORDER BY id")
            .unwrap()
            .query_map([app], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }

    #[test]
    fn create_rename_recolor_relabel_delete_category() {
        let db = Database::open_in_memory().unwrap();
        let c = db
            .create_category("Clients", "#123abc", "productive", Some("client work"))
            .unwrap();
        assert_eq!(c.color, "#123ABC");
        assert_eq!(c.label, "productive");
        assert!(!c.is_starter);
        assert!(db
            .create_category("clients", "#123abc", "neutral", None)
            .is_err());
        assert!(db.create_category("X", "red", "neutral", None).is_err());
        assert!(db.create_category("X", "#000000", "great", None).is_err());

        add(&db, 0, 1_000, "tool.exe", None, Some(c.id));
        let c2 = db
            .update_category(
                c.id,
                &CategoryPatch {
                    name: Some("Customers".into()),
                    label: Some("distracting".into()),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(c2.name, "Customers");
        assert_eq!(c2.label, "distractive");
        assert_eq!(c2.color, "#123ABC");
        let score: f64 = db
            .conn()
            .query_row("SELECT productivity_score FROM app_events", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(score, 0.0);

        db.create_rule(c.id, "app", "tool").unwrap();
        assert_eq!(db.delete_category(c.id).unwrap(), 1);
        assert_eq!(cat_of(&db, "tool.exe"), vec![None]);
        assert!(db.list_rules(Some(c.id)).unwrap().is_empty());
        assert!(db.list_categories().unwrap().iter().all(|x| x.id != c.id));
    }

    #[test]
    fn starter_categories_cannot_be_deleted_but_can_be_renamed() {
        let db = Database::open_in_memory().unwrap();
        assert!(db.delete_category(1).is_err());
        let c = db
            .update_category(
                1,
                &CategoryPatch {
                    name: Some("Coding".into()),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(c.name, "Coding");
        assert!(c.is_starter);
        assert_eq!(db.list_categories().unwrap().len(), 18);
    }

    #[test]
    fn rule_crud_reclassifies_history() {
        let db = Database::open_in_memory().unwrap();
        add(&db, 0, 1_000, "mystery.exe", None, None);
        add(&db, 1_000, 2_000, "other.exe", None, None);

        let change = db.create_rule(5, "app", "Mystery.EXE").unwrap();
        let rule = change.rule.unwrap();
        assert_eq!(rule.pattern, "mystery");
        assert!(!rule.is_starter);
        assert_eq!(change.reclassified, 1);
        assert_eq!(cat_of(&db, "mystery.exe"), vec![Some(5)]);
        assert_eq!(cat_of(&db, "other.exe"), vec![None]);

        // Point the rule at another app: the first goes back, the second moves.
        let change = db
            .update_rule(
                rule.id,
                &RulePatch {
                    pattern: Some("other".into()),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(change.reclassified, 2);
        assert_eq!(cat_of(&db, "mystery.exe"), vec![None]);
        assert_eq!(cat_of(&db, "other.exe"), vec![Some(5)]);

        // Switch it off.
        db.update_rule(
            rule.id,
            &RulePatch {
                is_active: Some(false),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(cat_of(&db, "other.exe"), vec![None]);

        assert!(db.create_rule(5, "regex", "x").is_err());
        assert!(db.create_rule(999, "app", "x").is_err());
        assert!(db.create_rule(5, "app", "   ").is_err());
    }

    #[test]
    fn deleting_a_starter_rule_reclassifies_and_sticks() {
        let db = Database::open_in_memory().unwrap();
        add(&db, 0, 1_000, "slack.exe", None, Some(6));
        let slack = db
            .list_rules(Some(6))
            .unwrap()
            .into_iter()
            .find(|r| r.pattern == "slack")
            .unwrap();
        assert!(slack.is_starter);
        assert_eq!(db.delete_rule(slack.id).unwrap().reclassified, 1);
        assert_eq!(cat_of(&db, "slack.exe"), vec![None]);
    }

    #[test]
    fn title_rule_with_cyrillic_pattern_reclassifies() {
        let db = Database::open_in_memory().unwrap();
        db.insert_app_event(&crate::db::events::AppEventRow {
            started_at: 0,
            ended_at: 1_000,
            app: "word.exe".into(),
            exe_path: None,
            process_id: None,
            window_title: Some("ОТЧЁТ.docx".into()),
            url: None,
            domain: None,
            category_id: None,
            productivity_score: 0.5,
        })
        .unwrap();
        let change = db.create_rule(3, "window_title", "отчёт").unwrap();
        assert_eq!(change.reclassified, 1);
        assert_eq!(cat_of(&db, "word.exe"), vec![Some(3)]);
    }

    #[test]
    fn uncategorized_apps_and_domains_then_assign() {
        let db = Database::open_in_memory().unwrap();
        add(&db, 0, 10_000, "Mystery.exe", None, None);
        add(&db, 10_000, 15_000, "mystery.exe", None, None);
        // A site under a browser rule: categorized as Browsing (8), but no
        // domain rule covers it.
        add(
            &db,
            15_000,
            45_000,
            "chrome.exe",
            Some("www.example.org"),
            Some(8),
        );
        add(
            &db,
            45_000,
            50_000,
            "chrome.exe",
            Some("youtube.com"),
            Some(9),
        );
        add(&db, 50_000, 60_000, "code.exe", None, Some(1));

        let items = db.list_uncategorized(None, 0, 100_000).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].kind, "domain");
        assert_eq!(items[0].key, "example.org");
        assert_eq!(items[0].duration_ms, 30_000);
        assert_eq!(items[1].kind, "app");
        assert_eq!(items[1].key, "mystery");
        assert_eq!(items[1].display, "Mystery.exe");
        assert_eq!(items[1].duration_ms, 15_000);
        assert_eq!(items[1].event_count, 2);

        let change = db.assign_category("app", "mystery", 1).unwrap();
        assert_eq!(change.reclassified, 2);
        // Reassigning replaces the user's earlier rule instead of competing.
        db.assign_category("app", "mystery", 4).unwrap();
        assert_eq!(cat_of(&db, "mystery.exe"), vec![Some(4), Some(4)]);
        let user_rules: Vec<_> = db
            .list_rules(None)
            .unwrap()
            .into_iter()
            .filter(|r| r.pattern == "mystery")
            .collect();
        assert_eq!(user_rules.len(), 1);

        let change = db
            .assign_category("domain", "https://www.example.org/page", 4)
            .unwrap();
        assert_eq!(change.rule.unwrap().pattern, "example.org");
        assert_eq!(change.reclassified, 1);
        assert!(db.list_uncategorized(None, 0, 100_000).unwrap().is_empty());
    }

    #[test]
    fn normalizes_patterns() {
        assert_eq!(
            normalize_pattern("domain", "HTTPS://Sub.Example.com:8080/x?y").unwrap(),
            "sub.example.com"
        );
        assert_eq!(
            normalize_pattern("domain", "*.example.com").unwrap(),
            "example.com"
        );
        assert_eq!(
            normalize_pattern("exe", r"C:\Apps\Tool.EXE").unwrap(),
            "tool"
        );
        assert_eq!(
            normalize_pattern("window_title", "  Inbox ").unwrap(),
            "Inbox"
        );
        assert!(normalize_pattern("domain", "https://").is_err());
    }
}
