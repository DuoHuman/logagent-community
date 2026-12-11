//! User settings, stored as JSON next to the database.
//!
//! Only settings that this edition actually uses live here. Unknown keys in
//! the file are ignored and missing keys take their defaults, so the file can
//! be edited by hand.

use serde::{Deserialize, Serialize};
use std::path::Path;

pub const DEFAULT_AW_PORT: u16 = 5600;
pub const DEFAULT_AFK_THRESHOLD_SECS: u64 = 180;
pub const DEFAULT_FLUSH_INTERVAL_SECS: u64 = 300;
pub const DEFAULT_POLL_INTERVAL_MS: u64 = 1000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub tracking: TrackingConfig,
    pub privacy: PrivacyConfig,
    pub activitywatch: ActivityWatchConfig,
    /// Start with the operating system (mirrors the OS autostart entry).
    pub autostart: bool,
    /// Open hidden in the tray when started by the OS.
    pub start_minimized: bool,
    pub breaks: crate::breaks::config::BreaksConfig,
    pub gamification: crate::gamification::GamificationConfig,
    /// The first-run introduction was finished or skipped.
    pub onboarding_completed: bool,
    /// Interface language (window, tray, break window): system, en or ru.
    pub language: crate::i18n::LanguagePref,
    /// Productivity, focus and work/break metrics.
    pub metrics: crate::db::metrics::MetricsConfig,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TrackingConfig {
    /// Recording on/off (the tray "Pause tracking" item flips this).
    pub enabled: bool,
    /// How often the active window is sampled.
    pub poll_interval_ms: u64,
    /// No keyboard or mouse input for this long counts as away (AFK).
    pub afk_threshold_secs: u64,
    /// A long, unchanged segment is written out at least this often.
    pub flush_interval_secs: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PrivacyConfig {
    /// Store window titles. When false, titles are never written.
    pub record_window_titles: bool,
    /// Store full URLs from the browser extension. When false, only the
    /// domain is kept.
    pub record_urls: bool,
    /// Applications that are not recorded at all (name or exe, any case,
    /// with or without `.exe`).
    pub ignored_apps: Vec<String>,
    /// Applications whose window titles are replaced with nothing.
    pub masked_title_apps: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ActivityWatchConfig {
    /// Serve the ActivityWatch-compatible API on 127.0.0.1.
    pub enabled: bool,
    pub port: u16,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            tracking: TrackingConfig::default(),
            privacy: PrivacyConfig::default(),
            activitywatch: ActivityWatchConfig::default(),
            autostart: false,
            start_minimized: true,
            breaks: Default::default(),
            gamification: Default::default(),
            onboarding_completed: false,
            language: Default::default(),
            metrics: Default::default(),
        }
    }
}

impl Default for TrackingConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            poll_interval_ms: DEFAULT_POLL_INTERVAL_MS,
            afk_threshold_secs: DEFAULT_AFK_THRESHOLD_SECS,
            flush_interval_secs: DEFAULT_FLUSH_INTERVAL_SECS,
        }
    }
}

impl Default for PrivacyConfig {
    fn default() -> Self {
        Self {
            record_window_titles: true,
            record_urls: true,
            ignored_apps: Vec::new(),
            masked_title_apps: Vec::new(),
        }
    }
}

impl Default for ActivityWatchConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            port: DEFAULT_AW_PORT,
        }
    }
}

impl Config {
    /// Load the config file, or defaults when it is missing or unreadable.
    pub fn load(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(text) => match serde_json::from_str::<Config>(&text) {
                Ok(cfg) => cfg.sanitized(),
                Err(err) => {
                    log::warn!(
                        "config: {} is invalid ({err}); using defaults",
                        path.display()
                    );
                    Config::default()
                }
            },
            Err(_) => Config::default(),
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, path)
    }

    /// The interface language to show now.
    pub fn lang(&self) -> crate::i18n::Lang {
        self.language.resolve(crate::i18n::os_language().as_deref())
    }

    /// Clamp values that would break the recorder.
    pub fn sanitized(mut self) -> Self {
        let t = &mut self.tracking;
        t.poll_interval_ms = t.poll_interval_ms.clamp(250, 10_000);
        t.afk_threshold_secs = t.afk_threshold_secs.clamp(30, 3600);
        t.flush_interval_secs = t.flush_interval_secs.clamp(10, 300);
        if self.activitywatch.port == 0 {
            self.activitywatch.port = DEFAULT_AW_PORT;
        }
        self.breaks = self.breaks.sanitized();
        self.gamification = self.gamification.sanitized();
        self.metrics = self.metrics.sanitized();
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_documented_values() {
        let cfg = Config::default();
        assert_eq!(cfg.tracking.afk_threshold_secs, 180);
        assert_eq!(cfg.tracking.poll_interval_ms, 1000);
        assert_eq!(cfg.tracking.flush_interval_secs, 300);
        assert_eq!(cfg.activitywatch.port, 5600);
        assert!(cfg.tracking.enabled);
    }

    #[test]
    fn partial_file_fills_missing_keys_and_clamps() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        std::fs::write(
            &path,
            r#"{"tracking":{"afk_threshold_secs":5,"flush_interval_secs":9999},"activitywatch":{"port":5666},"unknown":1}"#,
        )
        .unwrap();
        let cfg = Config::load(&path);
        assert_eq!(cfg.tracking.afk_threshold_secs, 30);
        assert_eq!(cfg.tracking.flush_interval_secs, 300);
        assert_eq!(cfg.tracking.poll_interval_ms, 1000);
        assert_eq!(cfg.activitywatch.port, 5666);
    }

    #[test]
    fn save_then_load_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("config.json");
        let mut cfg = Config::default();
        cfg.privacy.ignored_apps.push("keepass".into());
        cfg.tracking.enabled = false;
        cfg.save(&path).unwrap();
        assert_eq!(Config::load(&path), cfg);
    }

    #[test]
    fn broken_file_falls_back_to_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        std::fs::write(&path, "{not json").unwrap();
        assert_eq!(Config::load(&path), Config::default());
    }
}
