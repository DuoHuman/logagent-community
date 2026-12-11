// Typed shapes and wrappers for the data, breaks and gamification commands
// (src-tauri/src/data_commands.rs, breaks_app.rs and the DTOs in db/*.rs,
// breaks/*.rs, gamification/*.rs). Keep in sync with the Rust structs.
// A command missing from the running build shows "not available".
//
// Conventions (from feat/c3-data): top-level invoke args are camelCase
// (categoryId, startDate, mergeGapSecs); fields inside `patch` / `block`
// objects and every response are snake_case; instants are Unix ms; dates
// are local "YYYY-MM-DD"; weeks start on Monday.

import { call } from './invoke';
import type { AppConfig, AppUsage } from './types';

export const COMMANDS = {
  // categories (feat/c3-data)
  listCategories: 'list_categories',
  createCategory: 'create_category',
  updateCategory: 'update_category',
  deleteCategory: 'delete_category',
  listCategoryRules: 'list_category_rules',
  createCategoryRule: 'create_category_rule',
  updateCategoryRule: 'update_category_rule',
  deleteCategoryRule: 'delete_category_rule',
  listUncategorized: 'list_uncategorized',
  assignCategory: 'assign_category',
  // timeline
  getTimeline: 'get_timeline',
  // calendar
  listPlannedBlocks: 'list_planned_blocks',
  createPlannedBlock: 'create_planned_block',
  updatePlannedBlock: 'update_planned_block',
  deletePlannedBlock: 'delete_planned_block',
  getCalendarItems: 'get_calendar_items',
  importIcs: 'import_ics',
  listIcsSources: 'list_ics_sources',
  deleteIcsSource: 'delete_ics_source',
  // day review, widget, usage
  getDayReview: 'get_day_review',
  closeDay: 'close_day',
  getDayNote: 'get_day_note',
  getWidgetState: 'get_widget_state',
  getUsageSeries: 'get_usage_series',
  getFocusMetrics: 'get_focus_metrics',
  getMetricsSeries: 'get_metrics_series',
  // breaks and gamification (feat/c4-breaks)
  getBreakState: 'get_break_state',
  postponeBreak: 'postpone_break',
  skipBreak: 'skip_break',
  finishBreak: 'finish_break',
  startBreakNow: 'start_break_now',
  setDnd: 'set_dnd',
  getBreakHistory: 'get_break_history',
  getBreakStats: 'get_break_stats',
  getProfile: 'get_profile',
  getAchievements: 'get_achievements',
  getXpHistory: 'get_xp_history',
  setBreakFullscreen: 'set_break_fullscreen',
} as const;

// ---------------------------------------------------------------- categories

export type CategoryLabel = 'productive' | 'neutral' | 'distractive';
/** Labels in timeline / review data also include unmatched activity. */
export type ActivityLabel = CategoryLabel | 'uncategorized';

/** db::category_admin::CategoryDto */
export interface Category {
  id: number;
  name: string;
  description: string | null;
  color: string;
  label: CategoryLabel;
  /** Starter categories (ids 1–18) can be renamed, recoloured or
   *  relabelled, but not deleted. */
  is_starter: boolean;
  rule_count: number;
}

/** db::category_admin::CategoryPatch (fields snake_case, all optional) */
export interface CategoryPatch {
  name?: string;
  color?: string;
  label?: CategoryLabel;
  description?: string;
}

export type RuleType = 'app' | 'exe' | 'window_title' | 'domain';

/** db::category_admin::RuleDto */
export interface CategoryRule {
  id: number;
  category_id: number;
  rule_type: RuleType;
  pattern: string;
  priority: number;
  is_active: boolean;
  /** Came with the app; the user's own rules win. */
  is_starter: boolean;
}

/** db::category_admin::RulePatch */
export interface RulePatch {
  category_id?: number;
  rule_type?: RuleType;
  pattern?: string;
  is_active?: boolean;
}

/** db::category_admin::RuleChange */
export interface RuleChange {
  rule: CategoryRule | null;
  /** Stored events whose category changed. */
  reclassified: number;
}

/** db::category_admin::UncategorizedItem */
export interface UncategorizedItem {
  kind: 'app' | 'domain';
  /** Normalized key to pass to assign_category. */
  key: string;
  display: string;
  duration_ms: number;
  event_count: number;
}

// ------------------------------------------------------------------ timeline

/** db::timeline::TimelineSession */
export interface TimelineSession {
  start: number;
  end: number;
  app: string;
  domain: string | null;
  /** Title of the longest segment (null when titles are not recorded). */
  title: string | null;
  category_id: number | null;
  category_name: string;
  color: string;
  label: ActivityLabel;
  /** Recorded time inside the session (gaps excluded). */
  active_ms: number;
  segment_count: number;
  /** Contains the segment that is still being recorded. */
  live: boolean;
}

/** db::timeline::AwaySpan */
export interface AwaySpan {
  start: number;
  end: number;
  ongoing: boolean;
}

/** db::timeline::HourBucket */
export interface HourBucket {
  /** Start of the local hour. */
  start: number;
  active_ms: number;
  /** Longest first. */
  by_category: { category_id: number | null; ms: number }[];
}

/** db::timeline::LegendEntry */
export interface LegendEntry {
  category_id: number | null;
  name: string;
  color: string;
  label: ActivityLabel;
}

/** db::timeline::Timeline */
export interface Timeline {
  start: number;
  end: number;
  merge_gap_ms: number;
  sessions: TimelineSession[];
  away: AwaySpan[];
  hours: HourBucket[];
  /** Every category that appears in sessions / hours. */
  legend: LegendEntry[];
}

// ------------------------------------------------------------------ calendar

export type Recurrence = 'none' | 'daily' | 'weekdays' | 'weekly';

/** db::calendar::PlannedBlock */
export interface PlannedBlock {
  id: number;
  title: string;
  category_id: number | null;
  start_at: number;
  end_at: number;
  recurrence: Recurrence;
  /** Last local day (inclusive) of a repeating block. */
  repeat_until: string | null;
  notes: string | null;
}

/** db::calendar::PlannedBlockInput (the `block` argument, snake_case) */
export interface PlannedBlockInput {
  title: string;
  category_id: number | null;
  start_at: number;
  end_at: number;
  recurrence?: Recurrence | null;
  repeat_until?: string | null;
  notes?: string | null;
}

/** db::calendar::CalendarItem */
export interface CalendarItem {
  kind: 'planned' | 'imported';
  /** Planned block id, or imported calendar (source) id. */
  id: number;
  title: string;
  start: number;
  end: number;
  all_day: boolean;
  category_id: number | null;
  color: string;
  /** Planned: none | daily | weekdays | weekly; imported: none | rrule. */
  recurrence: Recurrence | 'rrule';
  notes: string | null;
  location: string | null;
  source_name: string | null;
}

/** db::ics::IcsSource (import_ics / list_ics_sources) */
export interface IcsSource {
  id: number;
  /** Local .ics path or http(s):// / webcal:// URL. */
  location: string;
  name: string | null;
  imported_at: number | null;
  event_count: number;
  last_error: string | null;
}

// ---------------------------------------------------------------- day review

/** db::day_review::LabelSplit */
export interface LabelSplit {
  productive_ms: number;
  neutral_ms: number;
  distractive_ms: number;
  uncategorized_ms: number;
}

/** db::day_review::ReviewCategory */
export interface ReviewCategory {
  category_id: number | null;
  name: string;
  color: string;
  label: ActivityLabel;
  duration_ms: number;
}

/** db::day_review::DayNote */
export interface DayNote {
  date: string;
  note: string;
  /** Set when the day was closed. */
  closed_at: number | null;
  updated_at: number;
}

/** db::day_review::DayReview */
export interface DayReview {
  date: string;
  start: number;
  end: number;
  active_ms: number;
  afk_ms: number;
  first_activity: number | null;
  last_activity: number | null;
  top_apps: AppUsage[];
  top_categories: ReviewCategory[];
  split: LabelSplit;
  calendar: CalendarItem[];
  note: DayNote | null;
  /** Break outcomes of that day (same shape as get_break_stats). */
  breaks: BreakStats | null;
}

// -------------------------------------------------------- widget and usage

/** db::day_review::WidgetState */
export interface WidgetState {
  now: number;
  /** Active time today (local day). */
  active_ms_today: number;
  /** Current continuous active stretch; 0 when away or paused. */
  stretch_ms: number;
  stretch_since: number | null;
  paused: boolean;
  away: boolean;
  current_app: string | null;
}

/** db::day_review::UsagePoint (LabelSplit fields are flattened in). */
export interface UsagePoint extends LabelSplit {
  /** First local day of the period. */
  period: string;
  start: number;
  end: number;
  active_ms: number;
  afk_ms: number;
}

export type UsageGroup = 'day' | 'week';

// ------------------------------------------------------------------- metrics

/** db::metrics::FocusMetrics. Percentages are 0..100; null when there is
 *  nothing to divide by. Formulas: README, "How metrics are calculated". */
export interface FocusMetrics {
  start: number;
  end: number;
  active_ms: number;
  productive_ms: number;
  neutral_ms: number;
  distractive_ms: number;
  uncategorized_ms: number;
  productivity_score: number | null;
  uncategorized_pct: number | null;
  distraction_pct: number | null;
  focus_ms: number;
  focus_pct: number | null;
  focus_blocks: number;
  longest_focus_ms: number;
  focus_min_minutes: number;
  work_ms: number;
  break_ms: number;
  break_count: number;
  ratio: number | null;
  minutes_per_break: number | null;
}

/** db::metrics::MetricsPoint (FocusMetrics flattened in). */
export interface MetricsPoint extends FocusMetrics {
  period: string;
}

// -------------------------------------------------------------------- breaks
// Mirrors branch feat/c4-breaks (src-tauri/src/breaks_app.rs,
// src-tauri/src/breaks/*.rs). All times in ms, durations in seconds where
// the field name says so.

export type BreakKind = 'micro' | 'short' | 'long';
export const BREAK_KINDS: BreakKind[] = ['micro', 'short', 'long'];
/** breaks::Outcome */
export type BreakOutcome = 'completed' | 'skipped' | 'postponed' | 'finished_early';

/** breaks::scheduler::KindState */
export interface KindState {
  kind: BreakKind;
  enabled: boolean;
  interval_secs: number;
  duration_secs: number;
  /** Active time counted towards this kind. */
  active_secs: number;
  /** Active time left until this kind is due (0 when due). */
  seconds_remaining: number;
}

/** breaks::scheduler::UpcomingState */
export interface UpcomingBreak {
  kind: BreakKind;
  scheduled_at: number;
  starts_at: number;
  starts_in_secs: number;
  /** The warning was shown. */
  warned: boolean;
  /** Held back by do-not-disturb or a full-screen application. */
  deferred: boolean;
  postpone_count: number;
  postpones_left: number;
}

/** breaks::scheduler::CurrentState */
export interface CurrentBreak {
  kind: BreakKind;
  scheduled_at: number;
  started_at: number;
  ends_at: number;
  duration_secs: number;
  remaining_secs: number;
  postpone_count: number;
  postpones_left: number;
}

/** breaks::config::DndConfig */
export interface DndConfig {
  enabled: boolean;
  /** Optional end; null = until turned off. */
  until: number | null;
}

/** breaks_app::BreakStateDto (scheduler Snapshot flattened in). Returned by
 *  get_break_state, postpone_break, skip_break, finish_break,
 *  start_break_now, set_dnd, and emitted every second as "break-state". */
export interface BreakState {
  enabled: boolean;
  paused: boolean;
  away: boolean;
  /** Why breaks are held back right now. */
  quiet: 'dnd' | 'fullscreen' | null;
  kinds: KindState[];
  upcoming: UpcomingBreak | null;
  current: CurrentBreak | null;
  dnd: DndConfig;
  dnd_active: boolean;
  sounds: boolean;
  /** Resolved interface language, used by the break window. */
  language?: 'en' | 'ru';
  fullscreen: FullscreenConfig;
}

/** breaks::config::KindConfig */
export interface BreakKindConfig {
  enabled: boolean;
  /** Active (non-away) time between two breaks of this kind. */
  interval_secs: number;
  duration_secs: number;
}

/** breaks::config::BreaksConfig — the `breaks` section of get_config.
 *  Written with update_break_settings (all but `dnd`) and set_dnd. */
export interface BreaksConfig {
  enabled: boolean;
  micro: BreakKindConfig;
  short: BreakKindConfig;
  long: BreakKindConfig;
  warning_secs: number;
  postpone_secs: number;
  max_postpones: number;
  quiet_in_fullscreen: boolean;
  sounds: boolean;
  dnd: DndConfig;
  /** Kinds whose running break covers the screen (not a strict mode). */
  fullscreen: FullscreenConfig;
}

/** breaks::config::FullscreenConfig */
export type FullscreenConfig = Record<BreakKind, boolean>;

/** breaks::store::HistoryRow */
export interface BreakRecord {
  id: number;
  kind: BreakKind;
  scheduled_at: number;
  started_at: number | null;
  ended_at: number;
  outcome: BreakOutcome;
  postpone_count: number;
  planned_secs: number;
}

/** breaks::store::BreakStats. `compliance` = completed / total, 0..1, or
 *  null without breaks. */
export interface BreakStats {
  total: number;
  completed: number;
  skipped: number;
  postponed: number;
  finished_early: number;
  postpones: number;
  compliance: number | null;
  by_kind: { kind: BreakKind; total: number; completed: number }[];
}

// -------------------------------------------------------------- gamification

/** gamification::levels::LevelInfo */
export interface LevelInfo {
  level: number;
  xp: number;
  level_start_xp: number;
  next_level_xp: number;
  xp_into_level: number;
  xp_to_next: number;
}

/** gamification::engine::Profile (LevelInfo flattened in). */
export interface Profile extends LevelInfo {
  streak: number;
  best_streak: number;
  freezes: number;
  max_freezes: number;
  freezes_used: number;
  today_active_minutes: number;
  /** Today already counts for the streak. */
  today_counts: boolean;
  streak_min_active_minutes: number;
}

/** gamification::engine::AchievementView */
export interface Achievement {
  id: string;
  title: string;
  description: string;
  xp: number;
  target: number;
  /** Current value, capped at the target. */
  progress: number;
  unlocked: boolean;
  unlocked_at: number | null;
}

/** gamification::store::XpEntry */
export interface XpEntry {
  source: string;
  ref: string;
  amount: number;
  at: number;
}

// -------------------------------------------------------------------- events
// Emitted by feat/c4-breaks. `sound` is a key for sounds/<key>.mp3, or null
// when sounds are off.

export type SoundKey = 'break-warning' | 'break-start' | 'break-end' | 'achievement' | 'level-up' | 'streak';

export interface BreakWarningEvent {
  kind: BreakKind;
  starts_at: number;
  starts_in_secs: number;
  sound: SoundKey | null;
}
export interface BreakStartedEvent {
  kind: BreakKind;
  started_at: number;
  ends_at: number;
  duration_secs: number;
  sound: SoundKey | null;
}
export interface BreakEndedEvent {
  kind: BreakKind;
  outcome: BreakOutcome;
  history_id: number | null;
  resume_at: number | null;
  postpone_count: number;
  sound: SoundKey | null;
}
export interface LevelUpEvent {
  level: number;
  previous_level: number;
  xp: number;
  sound: SoundKey | null;
}
export interface AchievementUnlockedEvent {
  id: string;
  title: string;
  description: string;
  xp: number;
  sound: SoundKey | null;
}

export const EVENTS = {
  breakState: 'break-state',
  breakWarning: 'break-warning',
  breakStarted: 'break-started',
  breakEnded: 'break-ended',
  levelUp: 'level-up',
  achievementUnlocked: 'achievement-unlocked',
} as const;

// ------------------------------------------------------------------ wrappers

export const api = {
  // categories
  listCategories: () => call<Category[]>(COMMANDS.listCategories),
  createCategory: (name: string, color: string, label: CategoryLabel, description?: string | null) =>
    call<Category>(COMMANDS.createCategory, { name, color, label, description: description ?? null }),
  updateCategory: (id: number, patch: CategoryPatch) => call<Category>(COMMANDS.updateCategory, { id, patch }),
  /** Returns the number of events that lost the category. */
  deleteCategory: (id: number) => call<number>(COMMANDS.deleteCategory, { id }),
  listCategoryRules: (categoryId?: number | null) =>
    call<CategoryRule[]>(COMMANDS.listCategoryRules, { categoryId: categoryId ?? null }),
  createCategoryRule: (categoryId: number, ruleType: RuleType, pattern: string) =>
    call<RuleChange>(COMMANDS.createCategoryRule, { categoryId, ruleType, pattern }),
  updateCategoryRule: (id: number, patch: RulePatch) => call<RuleChange>(COMMANDS.updateCategoryRule, { id, patch }),
  deleteCategoryRule: (id: number) => call<RuleChange>(COMMANDS.deleteCategoryRule, { id }),
  listUncategorized: (start: number, end: number) =>
    call<UncategorizedItem[]>(COMMANDS.listUncategorized, { start, end }),
  assignCategory: (kind: UncategorizedItem['kind'], key: string, categoryId: number) =>
    call<RuleChange>(COMMANDS.assignCategory, { kind, key, categoryId }),

  // timeline
  getTimeline: (start: number, end: number, mergeGapSecs?: number) =>
    call<Timeline>(COMMANDS.getTimeline, { start, end, mergeGapSecs: mergeGapSecs ?? null }),

  // calendar
  listPlannedBlocks: () => call<PlannedBlock[]>(COMMANDS.listPlannedBlocks),
  createPlannedBlock: (block: PlannedBlockInput) => call<PlannedBlock>(COMMANDS.createPlannedBlock, { block }),
  updatePlannedBlock: (id: number, block: PlannedBlockInput) =>
    call<PlannedBlock>(COMMANDS.updatePlannedBlock, { id, block }),
  deletePlannedBlock: (id: number) => call<void>(COMMANDS.deletePlannedBlock, { id }),
  getCalendarItems: (start: number, end: number) => call<CalendarItem[]>(COMMANDS.getCalendarItems, { start, end }),
  importIcs: (location: string) => call<IcsSource>(COMMANDS.importIcs, { location }),
  listIcsSources: () => call<IcsSource[]>(COMMANDS.listIcsSources),
  deleteIcsSource: (id: number) => call<void>(COMMANDS.deleteIcsSource, { id }),

  // day review, widget, usage
  getDayReview: (date: string) => call<DayReview>(COMMANDS.getDayReview, { date }),
  closeDay: (date: string, note: string) => call<DayNote>(COMMANDS.closeDay, { date, note }),
  getDayNote: (date: string) => call<DayNote | null>(COMMANDS.getDayNote, { date }),
  getWidgetState: () => call<WidgetState>(COMMANDS.getWidgetState),
  /** `endDate` is inclusive. */
  getFocusMetrics: (start: number, end: number) => call<FocusMetrics>(COMMANDS.getFocusMetrics, { start, end }),
  /** `endDate` is inclusive. */
  getMetricsSeries: (startDate: string, endDate: string, group: UsageGroup = 'day') =>
    call<MetricsPoint[]>(COMMANDS.getMetricsSeries, { startDate, endDate, group }),
  getUsageSeries: (startDate: string, endDate: string, group: UsageGroup = 'day') =>
    call<UsagePoint[]>(COMMANDS.getUsageSeries, { startDate, endDate, group }),

  // breaks and gamification
  getBreakState: () => call<BreakState>(COMMANDS.getBreakState),
  postponeBreak: () => call<BreakState>(COMMANDS.postponeBreak),
  skipBreak: () => call<BreakState>(COMMANDS.skipBreak),
  finishBreak: () => call<BreakState>(COMMANDS.finishBreak),
  startBreakNow: (kind: BreakKind) => call<BreakState>(COMMANDS.startBreakNow, { kind }),
  setDnd: (enabled: boolean, until?: number | null) =>
    call<BreakState>(COMMANDS.setDnd, { enabled, until: until ?? null }),
  getBreakHistory: (start: number, end: number) =>
    call<BreakRecord[]>(COMMANDS.getBreakHistory, { start, end }),
  getBreakStats: (start: number, end: number) => call<BreakStats>(COMMANDS.getBreakStats, { start, end }),
  getProfile: () => call<Profile>(COMMANDS.getProfile),
  getAchievements: () => call<Achievement[]>(COMMANDS.getAchievements),
  getXpHistory: (start: number, end: number) => call<XpEntry[]>(COMMANDS.getXpHistory, { start, end }),
  setBreakFullscreen: (kind: BreakKind, enabled: boolean) =>
    call<AppConfig>(COMMANDS.setBreakFullscreen, { kind, enabled }),
};
