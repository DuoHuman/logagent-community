//! Progress toasts: what is shown for an unlocked achievement or a new
//! level, and where. The texts here are English fallbacks; the UI shows
//! the translation keyed by the achievement id when it has one.

use super::achievements::Def;
use crate::i18n::Lang;
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ToastKind {
    Achievement,
    Level,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProgressToast {
    /// Increases with every toast; a popup closes only its own toast.
    pub seq: u64,
    pub kind: ToastKind,
    /// Achievement id (`first_day`, ...) or `level`.
    pub id: String,
    /// English fallback texts.
    pub title: String,
    pub description: String,
    pub xp: i64,
    /// The new level for a level toast.
    pub level: Option<u32>,
    /// The interface language to show the popup in.
    pub language: Lang,
}

impl ProgressToast {
    pub fn achievement(seq: u64, def: &Def, language: Lang) -> Self {
        Self {
            seq,
            kind: ToastKind::Achievement,
            id: def.id.to_string(),
            title: def.title.to_string(),
            description: def.description.to_string(),
            xp: def.xp,
            level: None,
            language,
        }
    }

    /// `xp`: total XP after the level-up.
    pub fn level_up(seq: u64, level: u32, xp: i64, language: Lang) -> Self {
        Self {
            seq,
            kind: ToastKind::Level,
            id: "level".to_string(),
            title: format!("Level {level}"),
            description: format!("{xp} XP in total"),
            xp,
            level: Some(level),
            language,
        }
    }
}

/// Where a toast goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastTarget {
    /// Not shown (progress events or toasts are off).
    None,
    /// Inside the main window, which is on screen.
    InApp,
    /// A small popup at the top right; the main window is hidden.
    Popup,
}

/// `progress`: `gamification.enabled`; `toasts`: `gamification.toasts`;
/// `main_on_screen`: the main window is visible and not minimized.
pub fn target(progress: bool, toasts: bool, main_on_screen: bool) -> ToastTarget {
    match (progress && toasts, main_on_screen) {
        (false, _) => ToastTarget::None,
        (true, true) => ToastTarget::InApp,
        (true, false) => ToastTarget::Popup,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gamification::achievements;

    #[test]
    fn target_follows_the_switches_and_the_window() {
        assert_eq!(target(true, true, true), ToastTarget::InApp);
        assert_eq!(target(true, true, false), ToastTarget::Popup);
        assert_eq!(target(true, false, false), ToastTarget::None);
        assert_eq!(target(false, true, true), ToastTarget::None);
    }

    #[test]
    fn payloads_carry_the_fallback_texts() {
        let def = achievements::find("first_break").unwrap();
        let t = ProgressToast::achievement(3, def, Lang::Ru);
        assert_eq!(t.kind, ToastKind::Achievement);
        assert_eq!(t.id, "first_break");
        assert_eq!(t.title, def.title);
        assert_eq!(t.xp, def.xp);
        let l = ProgressToast::level_up(4, 7, 1234, Lang::En);
        assert_eq!(l.level, Some(7));
        assert_eq!(l.title, "Level 7");
        let json = serde_json::to_value(&l).unwrap();
        assert_eq!(json["kind"], "level");
        assert_eq!(json["language"], "en");
    }
}
