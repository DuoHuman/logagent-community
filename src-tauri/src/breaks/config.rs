//! `breaks` section of `config.json`.

use super::BreakKind;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct KindConfig {
    pub enabled: bool,
    /// Active (non-away) time between two breaks of this kind.
    pub interval_secs: u64,
    /// Length of the break.
    pub duration_secs: u64,
}

/// Manual "Do not disturb". While on, breaks are not started and no
/// warnings are shown; a due break waits until it is off again.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DndConfig {
    pub enabled: bool,
    /// Optional end, Unix milliseconds. `None` = until turned off.
    pub until: Option<i64>,
}

impl DndConfig {
    pub fn is_active(&self, now_ms: i64) -> bool {
        self.enabled && self.until.map_or(true, |u| now_ms < u)
    }

    /// True when it was on with an end time that has passed.
    pub fn is_expired(&self, now_ms: i64) -> bool {
        self.enabled && self.until.is_some_and(|u| now_ms >= u)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BreaksConfig {
    // Each kind is read through `KindPatch`, so a key left out of one kind
    // takes that kind's own default, not another kind's.
    /// Master switch for timer breaks.
    pub enabled: bool,
    #[serde(deserialize_with = "micro_patch")]
    pub micro: KindConfig,
    #[serde(deserialize_with = "short_patch")]
    pub short: KindConfig,
    #[serde(deserialize_with = "long_patch")]
    pub long: KindConfig,
    /// A warning is shown this long before a break (0 = no warning).
    pub warning_secs: u64,
    /// How far "Postpone" moves a break.
    pub postpone_secs: u64,
    /// How many times one break may be postponed.
    pub max_postpones: u32,
    /// Do not start breaks while a full-screen application is in front.
    pub quiet_in_fullscreen: bool,
    /// Play sounds for break and progress events.
    pub sounds: bool,
    pub dnd: DndConfig,
    /// Show a running break of this kind full screen instead of in the
    /// small window. Not a strict mode: the buttons and Esc still work.
    pub fullscreen: FullscreenConfig,
}

/// Per-kind full-screen switch (`breaks.fullscreen` in `config.json`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FullscreenConfig {
    pub micro: bool,
    pub short: bool,
    pub long: bool,
}

impl Default for FullscreenConfig {
    fn default() -> Self {
        Self {
            micro: false,
            short: true,
            long: true,
        }
    }
}

impl FullscreenConfig {
    pub fn get(&self, kind: BreakKind) -> bool {
        match kind {
            BreakKind::Micro => self.micro,
            BreakKind::Short => self.short,
            BreakKind::Long => self.long,
        }
    }

    pub fn set(&mut self, kind: BreakKind, on: bool) {
        match kind {
            BreakKind::Micro => self.micro = on,
            BreakKind::Short => self.short = on,
            BreakKind::Long => self.long = on,
        }
    }
}

impl Default for BreaksConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            micro: KindConfig {
                enabled: true,
                interval_secs: 20 * 60,
                duration_secs: 20,
            },
            short: KindConfig {
                enabled: true,
                interval_secs: 60 * 60,
                duration_secs: 5 * 60,
            },
            long: KindConfig {
                enabled: true,
                interval_secs: 120 * 60,
                duration_secs: 15 * 60,
            },
            warning_secs: 60,
            postpone_secs: 5 * 60,
            max_postpones: 2,
            quiet_in_fullscreen: true,
            sounds: true,
            dnd: DndConfig::default(),
            fullscreen: FullscreenConfig::default(),
        }
    }
}

/// A kind as written in the file: any key may be missing.
#[derive(Deserialize, Default)]
#[serde(default)]
struct KindPatch {
    enabled: Option<bool>,
    interval_secs: Option<u64>,
    duration_secs: Option<u64>,
}

fn patched<'de, D: serde::Deserializer<'de>>(
    d: D,
    kind: BreakKind,
) -> Result<KindConfig, D::Error> {
    let p = KindPatch::deserialize(d)?;
    let base = BreaksConfig::default().kind(kind).clone();
    Ok(KindConfig {
        enabled: p.enabled.unwrap_or(base.enabled),
        interval_secs: p.interval_secs.unwrap_or(base.interval_secs),
        duration_secs: p.duration_secs.unwrap_or(base.duration_secs),
    })
}

fn micro_patch<'de, D: serde::Deserializer<'de>>(d: D) -> Result<KindConfig, D::Error> {
    patched(d, BreakKind::Micro)
}

fn short_patch<'de, D: serde::Deserializer<'de>>(d: D) -> Result<KindConfig, D::Error> {
    patched(d, BreakKind::Short)
}

fn long_patch<'de, D: serde::Deserializer<'de>>(d: D) -> Result<KindConfig, D::Error> {
    patched(d, BreakKind::Long)
}

impl BreaksConfig {
    pub fn kind(&self, kind: BreakKind) -> &KindConfig {
        match kind {
            BreakKind::Micro => &self.micro,
            BreakKind::Short => &self.short,
            BreakKind::Long => &self.long,
        }
    }

    /// Clamp values that would make the scheduler misbehave.
    pub fn sanitized(mut self) -> Self {
        for k in [&mut self.micro, &mut self.short, &mut self.long] {
            k.interval_secs = k.interval_secs.clamp(60, 24 * 3600);
            k.duration_secs = k.duration_secs.clamp(5, 3600);
        }
        self.warning_secs = self.warning_secs.min(600);
        self.postpone_secs = self.postpone_secs.clamp(30, 3600);
        self.max_postpones = self.max_postpones.min(10);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_partial_json() {
        let c: BreaksConfig =
            serde_json::from_str(r#"{"micro":{"interval_secs":5},"warning_secs":9999}"#).unwrap();
        let c = c.sanitized();
        assert_eq!(c.micro.interval_secs, 60);
        assert_eq!(c.micro.duration_secs, 20); // a missing key takes the micro default
        assert_eq!(c.warning_secs, 600);
        assert_eq!(c.long.duration_secs, 900);
        assert_eq!(c.max_postpones, 2);
        let text = serde_json::to_string(&BreaksConfig::default()).unwrap();
        let back: BreaksConfig = serde_json::from_str(&text).unwrap();
        assert_eq!(back, BreaksConfig::default());
    }

    #[test]
    fn fullscreen_defaults_and_partial_json() {
        let c = BreaksConfig::default();
        assert!(!c.fullscreen.get(BreakKind::Micro));
        assert!(c.fullscreen.get(BreakKind::Short));
        assert!(c.fullscreen.get(BreakKind::Long));
        // An older file without the key, and a file with one kind only.
        let c: BreaksConfig = serde_json::from_str(r#"{"enabled":true}"#).unwrap();
        assert_eq!(c.fullscreen, FullscreenConfig::default());
        let c: BreaksConfig = serde_json::from_str(r#"{"fullscreen":{"long":false}}"#).unwrap();
        assert!(c.fullscreen.short);
        assert!(!c.fullscreen.long);
        let mut f = FullscreenConfig::default();
        f.set(BreakKind::Micro, true);
        assert!(f.get(BreakKind::Micro));
    }

    #[test]
    fn dnd_until() {
        let d = DndConfig {
            enabled: true,
            until: Some(1_000),
        };
        assert!(d.is_active(999));
        assert!(!d.is_active(1_000));
        assert!(d.is_expired(1_000));
        let forever = DndConfig {
            enabled: true,
            until: None,
        };
        assert!(forever.is_active(i64::MAX));
        assert!(!forever.is_expired(i64::MAX));
        assert!(!DndConfig::default().is_active(0));
    }
}
