//! Changes to `config.json` made from the Settings screen.
//!
//! Each change is checked first and refused with a message when a value is
//! out of range; nothing is clamped silently. The caller applies a change
//! to a copy of the config, saves it, and only then makes it the running
//! config (see the `settings_commands` module of the binary).

use crate::breaks::config::KindConfig;
use crate::breaks::BreakKind;
use crate::config::Config;
use serde::{Deserialize, Serialize};

/// Break interval: one minute to one day.
pub const INTERVAL_SECS: (u64, u64) = (60, 24 * 3600);
/// Break length: five seconds to one hour.
pub const DURATION_SECS: (u64, u64) = (5, 3600);
/// Warning before a break: off (0) to ten minutes.
pub const WARNING_SECS: (u64, u64) = (0, 600);
/// How far "Postpone" moves a break: 30 seconds to one hour.
pub const POSTPONE_SECS: (u64, u64) = (30, 3600);
/// How many times one break may be postponed.
pub const MAX_POSTPONES: (u32, u32) = (0, 10);
/// No input for this long counts as away: 30 seconds to one hour.
pub const AFK_SECS: (u64, u64) = (30, 3600);
/// At most this many applications per list.
pub const MAX_APPS: usize = 200;
/// An application name or path longer than this is refused.
pub const MAX_APP_LEN: usize = 260;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KindSettings {
    pub enabled: bool,
    pub interval_secs: u64,
    pub duration_secs: u64,
}

/// The break schedule as edited in Settings. Do-not-disturb is not part of
/// it: it has its own command and is left as it is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BreakSettings {
    pub enabled: bool,
    pub micro: KindSettings,
    pub short: KindSettings,
    pub long: KindSettings,
    pub warning_secs: u64,
    pub postpone_secs: u64,
    pub max_postpones: u32,
    pub quiet_in_fullscreen: bool,
    pub sounds: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PrivacySettings {
    pub record_window_titles: bool,
    pub record_urls: bool,
    pub ignored_apps: Vec<String>,
    pub masked_title_apps: Vec<String>,
}

fn in_range<T: PartialOrd + std::fmt::Display + Copy>(
    name: &str,
    value: T,
    (min, max): (T, T),
) -> Result<T, String> {
    if value < min || value > max {
        Err(format!("{name} must be between {min} and {max}"))
    } else {
        Ok(value)
    }
}

fn kind(name: BreakKind, k: &KindSettings) -> Result<KindConfig, String> {
    let n = name.as_str();
    let interval = in_range(
        &format!("{n}.interval_secs"),
        k.interval_secs,
        INTERVAL_SECS,
    )?;
    let duration = in_range(
        &format!("{n}.duration_secs"),
        k.duration_secs,
        DURATION_SECS,
    )?;
    if duration >= interval {
        return Err(format!(
            "{n}.duration_secs must be shorter than {n}.interval_secs"
        ));
    }
    Ok(KindConfig {
        enabled: k.enabled,
        interval_secs: interval,
        duration_secs: duration,
    })
}

/// Replace the break schedule; do-not-disturb stays as it is.
pub fn apply_breaks(cfg: &mut Config, s: &BreakSettings) -> Result<(), String> {
    let micro = kind(BreakKind::Micro, &s.micro)?;
    let short = kind(BreakKind::Short, &s.short)?;
    let long = kind(BreakKind::Long, &s.long)?;
    let warning = in_range("warning_secs", s.warning_secs, WARNING_SECS)?;
    let postpone = in_range("postpone_secs", s.postpone_secs, POSTPONE_SECS)?;
    let max_postpones = in_range("max_postpones", s.max_postpones, MAX_POSTPONES)?;
    let b = &mut cfg.breaks;
    b.enabled = s.enabled;
    b.micro = micro;
    b.short = short;
    b.long = long;
    b.warning_secs = warning;
    b.postpone_secs = postpone;
    b.max_postpones = max_postpones;
    b.quiet_in_fullscreen = s.quiet_in_fullscreen;
    b.sounds = s.sounds;
    Ok(())
}

/// Trim, drop empty entries and duplicates (any case), keep the order.
pub fn normalize_app_list(name: &str, list: &[String]) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for raw in list {
        let app = raw.trim();
        if app.is_empty() {
            continue;
        }
        if app.chars().count() > MAX_APP_LEN {
            return Err(format!(
                "{name}: an entry is longer than {MAX_APP_LEN} characters"
            ));
        }
        if app.chars().any(char::is_control) {
            return Err(format!("{name}: an entry contains a control character"));
        }
        if !out.iter().any(|a| a.eq_ignore_ascii_case(app)) {
            out.push(app.to_string());
        }
    }
    if out.len() > MAX_APPS {
        return Err(format!("{name}: at most {MAX_APPS} applications"));
    }
    Ok(out)
}

pub fn apply_privacy(cfg: &mut Config, s: &PrivacySettings) -> Result<(), String> {
    let ignored = normalize_app_list("ignored_apps", &s.ignored_apps)?;
    let masked = normalize_app_list("masked_title_apps", &s.masked_title_apps)?;
    let p = &mut cfg.privacy;
    p.record_window_titles = s.record_window_titles;
    p.record_urls = s.record_urls;
    p.ignored_apps = ignored;
    p.masked_title_apps = masked;
    Ok(())
}

pub fn apply_afk_threshold(cfg: &mut Config, secs: u64) -> Result<(), String> {
    cfg.tracking.afk_threshold_secs = in_range("afk_threshold_secs", secs, AFK_SECS)?;
    Ok(())
}

/// Toasts for achievements and new levels (`gamification.toasts`).
pub fn apply_progress_toasts(cfg: &mut Config, enabled: bool) {
    cfg.gamification.toasts = enabled;
}

pub fn apply_gamification(cfg: &mut Config, enabled: bool) {
    cfg.gamification.enabled = enabled;
}

/// `language`: "system", "en" or "ru".
pub fn apply_language(cfg: &mut Config, language: &str) -> Result<(), String> {
    cfg.language = crate::i18n::LanguagePref::parse(language)
        .ok_or_else(|| format!("unknown language: {language}"))?;
    Ok(())
}

pub fn apply_onboarding_completed(cfg: &mut Config, completed: bool) {
    cfg.onboarding_completed = completed;
}

/// Ports the ActivityWatch-compatible API may move to (no privileged ports).
pub const AW_PORT: (u16, u16) = (1024, 65535);

/// `kind`: "micro", "short" or "long". Turns the full-screen break on or off
/// for that kind (`breaks.fullscreen`); applies from the next break.
pub fn apply_break_fullscreen(cfg: &mut Config, kind: &str, enabled: bool) -> Result<(), String> {
    let kind = BreakKind::parse(kind).ok_or_else(|| format!("unknown break kind: {kind}"))?;
    cfg.breaks.fullscreen.set(kind, enabled);
    Ok(())
}

/// Check a port for the ActivityWatch-compatible API. Binding it is the
/// caller's job: the port is saved only once the server listens on it.
pub fn check_activitywatch_port(port: u16) -> Result<u16, String> {
    in_range("activitywatch.port", port, AW_PORT)
}

/// The API listens on `port`: keep it, and keep the API on.
pub fn apply_activitywatch_port(cfg: &mut Config, port: u16) -> Result<(), String> {
    cfg.activitywatch.port = check_activitywatch_port(port)?;
    cfg.activitywatch.enabled = true;
    Ok(())
}

#[cfg(test)]
mod port_and_fullscreen_tests {
    use super::*;

    #[test]
    fn break_fullscreen_per_kind() {
        let mut cfg = Config::default();
        apply_break_fullscreen(&mut cfg, "micro", true).unwrap();
        apply_break_fullscreen(&mut cfg, "long", false).unwrap();
        assert!(cfg.breaks.fullscreen.micro);
        assert!(cfg.breaks.fullscreen.short);
        assert!(!cfg.breaks.fullscreen.long);
        assert!(apply_break_fullscreen(&mut cfg, "huge", true).is_err());
    }

    #[test]
    fn activitywatch_port_range() {
        let mut cfg = Config::default();
        cfg.activitywatch.enabled = false;
        apply_activitywatch_port(&mut cfg, 5617).unwrap();
        assert_eq!(cfg.activitywatch.port, 5617);
        assert!(cfg.activitywatch.enabled);
        assert!(apply_activitywatch_port(&mut cfg, 80).is_err());
        assert_eq!(cfg.activitywatch.port, 5617);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::breaks::config::DndConfig;

    fn breaks_of(cfg: &Config) -> BreakSettings {
        let k = |c: &KindConfig| KindSettings {
            enabled: c.enabled,
            interval_secs: c.interval_secs,
            duration_secs: c.duration_secs,
        };
        let b = &cfg.breaks;
        BreakSettings {
            enabled: b.enabled,
            micro: k(&b.micro),
            short: k(&b.short),
            long: k(&b.long),
            warning_secs: b.warning_secs,
            postpone_secs: b.postpone_secs,
            max_postpones: b.max_postpones,
            quiet_in_fullscreen: b.quiet_in_fullscreen,
            sounds: b.sounds,
        }
    }

    #[test]
    fn breaks_change_keeps_do_not_disturb() {
        let mut cfg = Config::default();
        cfg.breaks.dnd = DndConfig {
            enabled: true,
            until: Some(42),
        };
        let mut s = breaks_of(&cfg);
        s.short.interval_secs = 45 * 60;
        s.sounds = false;
        s.long.enabled = false;
        apply_breaks(&mut cfg, &s).unwrap();
        assert_eq!(cfg.breaks.short.interval_secs, 2700);
        assert!(!cfg.breaks.sounds);
        assert!(!cfg.breaks.long.enabled);
        assert_eq!(cfg.breaks.dnd.until, Some(42));
        // The result is what `sanitized` would keep anyway.
        assert_eq!(cfg.breaks.clone().sanitized(), cfg.breaks);
    }

    #[test]
    fn out_of_range_breaks_are_refused_and_change_nothing() {
        let base = Config::default();
        let cases: [fn(&mut BreakSettings); 7] = [
            |s| s.micro.interval_secs = 59,
            |s| s.long.interval_secs = 24 * 3600 + 1,
            |s| s.short.duration_secs = 4,
            |s| s.micro.duration_secs = s.micro.interval_secs,
            |s| s.warning_secs = 601,
            |s| s.postpone_secs = 10,
            |s| s.max_postpones = 11,
        ];
        for change in cases {
            let mut cfg = base.clone();
            let mut s = breaks_of(&cfg);
            change(&mut s);
            assert!(apply_breaks(&mut cfg, &s).is_err());
            assert_eq!(cfg, base);
        }
        let mut cfg = base.clone();
        let mut s = breaks_of(&cfg);
        s.micro.interval_secs = 10;
        assert_eq!(
            apply_breaks(&mut cfg, &s).unwrap_err(),
            "micro.interval_secs must be between 60 and 86400"
        );
    }

    #[test]
    fn privacy_lists_are_cleaned() {
        let mut cfg = Config::default();
        let s = PrivacySettings {
            record_window_titles: false,
            record_urls: false,
            ignored_apps: vec![
                " KeePassXC.exe ".into(),
                "".into(),
                "keepassxc.EXE".into(),
                "Bank".into(),
            ],
            masked_title_apps: vec!["Telegram".into()],
        };
        apply_privacy(&mut cfg, &s).unwrap();
        assert!(!cfg.privacy.record_window_titles);
        assert!(!cfg.privacy.record_urls);
        assert_eq!(cfg.privacy.ignored_apps, vec!["KeePassXC.exe", "Bank"]);
        assert_eq!(cfg.privacy.masked_title_apps, vec!["Telegram"]);
    }

    #[test]
    fn bad_privacy_lists_are_refused() {
        let base = Config::default();
        let mut s = PrivacySettings {
            record_window_titles: true,
            record_urls: true,
            ignored_apps: vec!["a\u{0}b".into()],
            masked_title_apps: vec![],
        };
        let mut cfg = base.clone();
        assert!(apply_privacy(&mut cfg, &s).is_err());
        s.ignored_apps = vec!["x".repeat(MAX_APP_LEN + 1)];
        assert!(apply_privacy(&mut cfg, &s).is_err());
        s.ignored_apps = (0..=MAX_APPS).map(|i| format!("app{i}")).collect();
        assert!(apply_privacy(&mut cfg, &s).is_err());
        assert_eq!(cfg, base);
    }

    #[test]
    fn language_values() {
        let mut cfg = Config::default();
        assert_eq!(cfg.language, crate::i18n::LanguagePref::System);
        apply_language(&mut cfg, "ru").unwrap();
        assert_eq!(cfg.language, crate::i18n::LanguagePref::Ru);
        assert!(apply_language(&mut cfg, "fr").is_err());
        assert_eq!(cfg.language, crate::i18n::LanguagePref::Ru);
        let text = serde_json::to_string(&cfg).unwrap();
        assert!(text.contains("\"language\":\"ru\""));
    }

    #[test]
    fn afk_threshold_range() {
        let mut cfg = Config::default();
        apply_afk_threshold(&mut cfg, 300).unwrap();
        assert_eq!(cfg.tracking.afk_threshold_secs, 300);
        assert!(apply_afk_threshold(&mut cfg, 29).is_err());
        assert!(apply_afk_threshold(&mut cfg, 3601).is_err());
        assert_eq!(cfg.tracking.afk_threshold_secs, 300);
    }

    #[test]
    fn flags_and_round_trip_through_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        let mut cfg = Config::default();
        assert!(!cfg.onboarding_completed);
        apply_gamification(&mut cfg, false);
        apply_onboarding_completed(&mut cfg, true);
        cfg.save(&path).unwrap();
        let back = Config::load(&path);
        assert!(!back.gamification.enabled);
        assert!(back.onboarding_completed);
    }

    #[test]
    fn settings_deserialize_from_the_ui_shape() {
        let s: BreakSettings = serde_json::from_str(
            r#"{"enabled":true,"micro":{"enabled":true,"interval_secs":1200,"duration_secs":20},
                "short":{"enabled":true,"interval_secs":3600,"duration_secs":300},
                "long":{"enabled":false,"interval_secs":7200,"duration_secs":900},
                "warning_secs":60,"postpone_secs":300,"max_postpones":2,
                "quiet_in_fullscreen":true,"sounds":true}"#,
        )
        .unwrap();
        let mut cfg = Config::default();
        apply_breaks(&mut cfg, &s).unwrap();
        assert!(!cfg.breaks.long.enabled);
    }
}
