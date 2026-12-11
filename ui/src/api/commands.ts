// Typed wrappers for the commands that exist in src-tauri/src/main.rs.

import { call } from './invoke';
import type { AppConfig, AppStatus, AwServerStatus, BasicUsage, BreakSettings, PrivacySettings } from './types';

export function getBasicUsage(start: number, end: number): Promise<BasicUsage> {
  return call<BasicUsage>('get_basic_usage', { start, end });
}

export function getStatus(): Promise<AppStatus> {
  return call<AppStatus>('get_status');
}

export function getConfig(): Promise<AppConfig> {
  return call<AppConfig>('get_config');
}

export function setTracking(enabled: boolean): Promise<void> {
  return call<void>('set_tracking', { enabled });
}

export function setAutostart(enabled: boolean): Promise<void> {
  return call<void>('set_autostart', { enabled });
}

// Settings writes. Each validates on the backend, saves config.json, applies
// the change live and returns the config as saved.

export function updateBreakSettings(settings: BreakSettings): Promise<AppConfig> {
  return call<AppConfig>('update_break_settings', { settings });
}

export function setGamificationEnabled(enabled: boolean): Promise<AppConfig> {
  return call<AppConfig>('set_gamification_enabled', { enabled });
}

export function updatePrivacySettings(settings: PrivacySettings): Promise<AppConfig> {
  return call<AppConfig>('update_privacy_settings', { settings });
}

export function setAfkThreshold(secs: number): Promise<AppConfig> {
  return call<AppConfig>('set_afk_threshold', { secs });
}

export function setLanguage(language: 'system' | 'en' | 'ru'): Promise<AppConfig> {
  return call<AppConfig>('set_language', { language });
}

export function setOnboardingCompleted(completed: boolean): Promise<AppConfig> {
  return call<AppConfig>('set_onboarding_completed', { completed });
}

/** The editable part of the break config. */
export function breakSettingsOf(c: AppConfig): BreakSettings | null {
  const b = c.breaks;
  if (!b) return null;
  const k = (x: { enabled: boolean; interval_secs: number; duration_secs: number }) => ({
    enabled: x.enabled,
    interval_secs: x.interval_secs,
    duration_secs: x.duration_secs,
  });
  return {
    enabled: b.enabled,
    micro: k(b.micro),
    short: k(b.short),
    long: k(b.long),
    warning_secs: b.warning_secs,
    postpone_secs: b.postpone_secs,
    max_postpones: b.max_postpones,
    quiet_in_fullscreen: b.quiet_in_fullscreen,
    sounds: b.sounds,
  };
}

export function privacySettingsOf(c: AppConfig): PrivacySettings {
  return {
    record_window_titles: c.privacy.record_window_titles,
    record_urls: c.privacy.record_urls,
    ignored_apps: [...c.privacy.ignored_apps],
    masked_title_apps: [...c.privacy.masked_title_apps],
  };
}

/** Move the ActivityWatch API to `port` live (or retry the current one).
 *  Fails without changing anything when the port is busy. */
export function setActivitywatchPort(port: number): Promise<AwServerStatus> {
  return call<AwServerStatus>('set_activitywatch_port', { port });
}

/** Toasts for achievements and new levels (`gamification.toasts`). */
export function setProgressToasts(enabled: boolean): Promise<AppConfig> {
  return call<AppConfig>('set_progress_toasts', { enabled });
}

/** Show a sample toast after `delaySecs` (time to hide the window). */
export function previewProgressToast(delaySecs = 0): Promise<void> {
  return call<void>('preview_progress_toast', { delaySecs });
}
