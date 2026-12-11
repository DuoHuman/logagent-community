// Shapes returned by the commands that exist today in src-tauri/src/main.rs.
import type { BreaksConfig } from './contracts';

// Keep in sync with the Rust structs (serde field names, snake_case).

/** db::usage::AppUsage */
export interface AppUsage {
  app: string;
  duration_ms: number;
  /** Category with the most time for this app in the period (null: none). */
  category_id: number | null;
}

/** db::usage::DomainUsage */
export interface DomainUsage {
  domain: string;
  duration_ms: number;
  /** Category with the most time on this site in the period. */
  category_id: number | null;
}

/** db::usage::CategoryUsage. `category_id` is null for unmatched activity
 * (the backend then sends the English name "Uncategorized"). */
export interface CategoryUsage {
  category_id: number | null;
  name: string;
  color: string;
  duration_ms: number;
}

/** db::usage::BasicUsage, times in Unix milliseconds. */
export interface BasicUsage {
  start: number;
  end: number;
  active_ms: number;
  afk_ms: number;
  by_app: AppUsage[];
  by_domain: DomainUsage[];
  by_category: CategoryUsage[];
}

/** recorder::RecorderStatus */
export interface RecorderStatus {
  platform_supported: boolean;
  paused: boolean;
  away: boolean;
  current_app: string | null;
  current_since: number | null;
  fullscreen: boolean;
}

/** main.rs AwServerStatus */
export interface AwServerStatus {
  enabled: boolean;
  port: number;
  listening: boolean;
  error: string | null;
  /** Another program holds the port (or the system reserved it). */
  port_busy: boolean;
  /** The port the official browser extension sends to (5600). */
  extension_port: number;
}

/** main.rs StatusDto (get_status) */
export interface AppStatus {
  recorder: RecorderStatus;
  activitywatch: AwServerStatus;
  autostart: boolean;
  data_dir: string;
}

/** config::Config (get_config) */
export interface AppConfig {
  tracking: {
    enabled: boolean;
    poll_interval_ms: number;
    afk_threshold_secs: number;
    flush_interval_secs: number;
  };
  privacy: {
    record_window_titles: boolean;
    record_urls: boolean;
    ignored_apps: string[];
    masked_title_apps: string[];
  };
  activitywatch: {
    enabled: boolean;
    port: number;
  };
  autostart: boolean;
  start_minimized: boolean;
  /** breaks::config::BreaksConfig (missing in builds without breaks). */
  breaks?: BreaksConfig;
  /** gamification::GamificationConfig */
  gamification?: {
    enabled: boolean;
    streak_min_active_minutes: number;
    /** Toasts for achievements and new levels (separate from sounds). */
    toasts?: boolean;
  };
  /** The first-run introduction was finished (missing in older builds). */
  onboarding_completed?: boolean;
  /** Interface language for the window, tray and break window. */
  language?: 'system' | 'en' | 'ru';
}

/** settings::KindSettings */
export interface KindSettings {
  enabled: boolean;
  interval_secs: number;
  duration_secs: number;
}

/** settings::BreakSettings: the break schedule without do-not-disturb. */
export interface BreakSettings {
  enabled: boolean;
  micro: KindSettings;
  short: KindSettings;
  long: KindSettings;
  warning_secs: number;
  postpone_secs: number;
  max_postpones: number;
  quiet_in_fullscreen: boolean;
  sounds: boolean;
}

/** settings::PrivacySettings */
export interface PrivacySettings {
  record_window_titles: boolean;
  record_urls: boolean;
  ignored_apps: string[];
  masked_title_apps: string[];
}

/** Limits checked by the backend (src-tauri/src/settings.rs). */
export const LIMITS = {
  intervalSecs: [60, 24 * 3600],
  durationSecs: [5, 3600],
  warningSecs: [0, 600],
  postponeSecs: [30, 3600],
  maxPostpones: [0, 10],
  afkSecs: [30, 3600],
} as const;
