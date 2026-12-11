//! Tauri commands for categories, timeline, calendar, day review, widget
//! and usage series. The logic lives in `logagent_community::db`; these
//! wrappers add the recorder's in-memory state and reload the recorder's
//! rules after a rule change.
//!
//! All commands run off the UI thread (`async`). Times are Unix ms; dates
//! are local `YYYY-MM-DD`. From JavaScript, arguments are camelCase
//! (`categoryId`, `mergeGapSecs`, ...).

use super::{lock, AppState};
use logagent_community::db::calendar::{CalendarItem, PlannedBlock, PlannedBlockInput};
use logagent_community::db::category_admin::{
    CategoryDto, CategoryPatch, RuleChange, RuleDto, RulePatch, UncategorizedItem,
};
use logagent_community::db::day_review::{DayNote, DayReview, UsagePoint, WidgetState};
use logagent_community::db::ics::IcsSource;
use logagent_community::db::metrics::{FocusMetrics, MetricsPoint};
use logagent_community::db::timeline::Timeline;
use std::sync::Arc;
use tauri::State;

type S<'a> = State<'a, Arc<AppState>>;

/// Apply a rule change to the running recorder too.
fn reloaded<T>(state: &AppState, result: Result<T, String>) -> Result<T, String> {
    if result.is_ok() {
        state.recorder.reload_rules();
    }
    result
}

// ---- categories and rules ----

#[tauri::command(async)]
pub fn list_categories(state: S<'_>) -> Result<Vec<CategoryDto>, String> {
    state.db.list_categories()
}

#[tauri::command(async)]
pub fn create_category(
    state: S<'_>,
    name: String,
    color: String,
    label: String,
    description: Option<String>,
) -> Result<CategoryDto, String> {
    state
        .db
        .create_category(&name, &color, &label, description.as_deref())
}

#[tauri::command(async)]
pub fn update_category(state: S<'_>, id: i64, patch: CategoryPatch) -> Result<CategoryDto, String> {
    reloaded(&state, state.db.update_category(id, &patch))
}

#[tauri::command(async)]
pub fn delete_category(state: S<'_>, id: i64) -> Result<usize, String> {
    reloaded(&state, state.db.delete_category(id))
}

#[tauri::command(async)]
pub fn list_category_rules(state: S<'_>, category_id: Option<i64>) -> Result<Vec<RuleDto>, String> {
    state.db.list_rules(category_id)
}

#[tauri::command(async)]
pub fn create_category_rule(
    state: S<'_>,
    category_id: i64,
    rule_type: String,
    pattern: String,
) -> Result<RuleChange, String> {
    reloaded(
        &state,
        state.db.create_rule(category_id, &rule_type, &pattern),
    )
}

#[tauri::command(async)]
pub fn update_category_rule(state: S<'_>, id: i64, patch: RulePatch) -> Result<RuleChange, String> {
    reloaded(&state, state.db.update_rule(id, &patch))
}

#[tauri::command(async)]
pub fn delete_category_rule(state: S<'_>, id: i64) -> Result<RuleChange, String> {
    reloaded(&state, state.db.delete_rule(id))
}

#[tauri::command(async)]
pub fn list_uncategorized(
    state: S<'_>,
    start: i64,
    end: i64,
) -> Result<Vec<UncategorizedItem>, String> {
    let live = state.recorder.live();
    state.db.list_uncategorized(Some(&live), start, end)
}

#[tauri::command(async)]
pub fn assign_category(
    state: S<'_>,
    kind: String,
    key: String,
    category_id: i64,
) -> Result<RuleChange, String> {
    reloaded(&state, state.db.assign_category(&kind, &key, category_id))
}

// ---- timeline ----

#[tauri::command(async)]
pub fn get_timeline(
    state: S<'_>,
    start: i64,
    end: i64,
    merge_gap_secs: Option<i64>,
) -> Result<Timeline, String> {
    let live = state.recorder.live();
    state
        .db
        .get_timeline(Some(&live), start, end, merge_gap_secs)
}

// ---- calendar ----

#[tauri::command(async)]
pub fn list_planned_blocks(state: S<'_>) -> Result<Vec<PlannedBlock>, String> {
    state.db.list_planned_blocks()
}

#[tauri::command(async)]
pub fn create_planned_block(
    state: S<'_>,
    block: PlannedBlockInput,
) -> Result<PlannedBlock, String> {
    state.db.create_planned_block(&block)
}

#[tauri::command(async)]
pub fn update_planned_block(
    state: S<'_>,
    id: i64,
    block: PlannedBlockInput,
) -> Result<PlannedBlock, String> {
    state.db.update_planned_block(id, &block)
}

#[tauri::command(async)]
pub fn delete_planned_block(state: S<'_>, id: i64) -> Result<(), String> {
    state.db.delete_planned_block(id)
}

#[tauri::command(async)]
pub fn get_calendar_items(state: S<'_>, start: i64, end: i64) -> Result<Vec<CalendarItem>, String> {
    state.db.get_calendar_items(start, end)
}

/// Import or re-import a calendar from a local `.ics` path or an
/// `http(s)://` / `webcal://` URL (can take a while: runs on a blocking
/// thread).
#[tauri::command]
pub async fn import_ics(state: S<'_>, location: String) -> Result<IcsSource, String> {
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let source = db.import_ics(&location)?;
        if source.last_error.is_none() {
            if let Err(err) = logagent_community::gamification::mark_milestone(
                &db,
                logagent_community::gamification::MILESTONE_CALENDAR_IMPORT,
            ) {
                log::warn!("gamification: cannot mark calendar import: {err}");
            }
        }
        Ok(source)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command(async)]
pub fn list_ics_sources(state: S<'_>) -> Result<Vec<IcsSource>, String> {
    state.db.list_ics_sources()
}

#[tauri::command(async)]
pub fn delete_ics_source(state: S<'_>, id: i64) -> Result<(), String> {
    state.db.delete_ics_source(id)
}

// ---- day review, widget, usage series ----

#[tauri::command(async)]
pub fn get_day_review(state: S<'_>, date: String) -> Result<DayReview, String> {
    let live = state.recorder.live();
    state.db.get_day_review(Some(&live), &date)
}

#[tauri::command(async)]
pub fn close_day(state: S<'_>, date: String, note: String) -> Result<DayNote, String> {
    state.db.close_day(&date, &note)
}

#[tauri::command(async)]
pub fn get_day_note(state: S<'_>, date: String) -> Result<Option<DayNote>, String> {
    state.db.get_day_note(&date)
}

#[tauri::command(async)]
pub fn get_widget_state(state: S<'_>) -> Result<WidgetState, String> {
    let live = state.recorder.live();
    let max_gap_ms = lock(&state.config).tracking.afk_threshold_secs as i64 * 1000;
    state.db.get_widget_state(Some(&live), max_gap_ms)
}

#[tauri::command(async)]
pub fn get_usage_series(
    state: S<'_>,
    start_date: String,
    end_date: String,
    group: Option<String>,
) -> Result<Vec<UsagePoint>, String> {
    let live = state.recorder.live();
    state.db.get_usage_series(
        Some(&live),
        &start_date,
        &end_date,
        group.as_deref().unwrap_or("day"),
    )
}

// ---- metrics ----

/// Productivity, distraction, focus and work/break for `[start, end)`.
#[tauri::command(async)]
pub fn get_focus_metrics(state: S<'_>, start: i64, end: i64) -> Result<FocusMetrics, String> {
    let live = state.recorder.live();
    let (gap, cfg) = {
        let c = lock(&state.config);
        (
            c.tracking.afk_threshold_secs as i64 * 1000,
            c.metrics.clone(),
        )
    };
    state
        .db
        .get_focus_metrics(Some(&live), start, end, gap, &cfg)
}

/// The same metrics per local day or week (`group` = day | week).
#[tauri::command(async)]
pub fn get_metrics_series(
    state: S<'_>,
    start_date: String,
    end_date: String,
    group: Option<String>,
) -> Result<Vec<MetricsPoint>, String> {
    let live = state.recorder.live();
    let (gap, cfg) = {
        let c = lock(&state.config);
        (
            c.tracking.afk_threshold_secs as i64 * 1000,
            c.metrics.clone(),
        )
    };
    state.db.get_metrics_series(
        Some(&live),
        &start_date,
        &end_date,
        group.as_deref().unwrap_or("day"),
        gap,
        &cfg,
    )
}
