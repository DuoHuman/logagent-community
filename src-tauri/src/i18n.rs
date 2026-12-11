//! The interface language on the Rust side: the tray menu and the break
//! window title. The window's own texts are translated in the UI; both
//! follow the `language` setting in `config.json`.

use serde::{Deserialize, Deserializer, Serialize};

/// The language the user chose. `System` follows the operating system.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LanguagePref {
    #[default]
    System,
    En,
    Ru,
}

/// A language the interface is translated into.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    En,
    Ru,
}

impl LanguagePref {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "system" | "" => Some(Self::System),
            "en" => Some(Self::En),
            "ru" => Some(Self::Ru),
            _ => None,
        }
    }

    /// The language to show. `os` is the operating system's UI language
    /// tag (`ru`, `ru-RU`, `ru_RU.UTF-8`, ...), if known.
    pub fn resolve(self, os: Option<&str>) -> Lang {
        match self {
            Self::En => Lang::En,
            Self::Ru => Lang::Ru,
            Self::System => os.map(lang_of_tag).unwrap_or(Lang::En),
        }
    }
}

/// An unknown value in the file means "follow the system", so a typo does
/// not throw away the rest of the config.
impl<'de> Deserialize<'de> for LanguagePref {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let value = String::deserialize(d)?;
        Ok(Self::parse(&value).unwrap_or_default())
    }
}

/// Russian for any `ru` tag, English for everything else.
pub fn lang_of_tag(tag: &str) -> Lang {
    let base = tag
        .trim()
        .split(['-', '_', '.', '@'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if base == "ru" {
        Lang::Ru
    } else {
        Lang::En
    }
}

/// The operating system's UI language as a tag, if it can be read.
#[cfg(windows)]
pub fn os_language() -> Option<String> {
    // The low 10 bits of a LANGID are the primary language.
    let id = unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() };
    Some(
        match id & 0x3ff {
            0x19 => "ru",
            0x09 => "en",
            _ => "other",
        }
        .to_string(),
    )
}

#[cfg(not(windows))]
pub fn os_language() -> Option<String> {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|k| std::env::var(k).ok())
        .find(|v| !v.is_empty() && v != "C" && v != "POSIX")
}

/// Texts shown by the Rust side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Text {
    /// "Open <product>"
    Open,
    PauseTracking,
    ResumeTracking,
    StartWithSystem,
    BreakNow,
    DoNotDisturb,
    Quit,
    /// The tray tooltip while recording is paused.
    TooltipPaused,
    BreakWindowTitle,
}

pub fn text(lang: Lang, key: Text) -> String {
    let product = crate::PRODUCT_NAME;
    let s = match (lang, key) {
        (Lang::En, Text::Open) => return format!("Open {product}"),
        (Lang::Ru, Text::Open) => return format!("Открыть {product}"),
        (Lang::En, Text::PauseTracking) => "Pause tracking",
        (Lang::Ru, Text::PauseTracking) => "Приостановить запись",
        (Lang::En, Text::ResumeTracking) => "Resume tracking",
        (Lang::Ru, Text::ResumeTracking) => "Возобновить запись",
        (Lang::En, Text::StartWithSystem) => "Start with system",
        (Lang::Ru, Text::StartWithSystem) => "Запускать вместе с системой",
        (Lang::En, Text::BreakNow) => "Break now",
        (Lang::Ru, Text::BreakNow) => "Перерыв сейчас",
        (Lang::En, Text::DoNotDisturb) => "Do not disturb",
        (Lang::Ru, Text::DoNotDisturb) => "Не беспокоить",
        (Lang::En, Text::Quit) => "Quit",
        (Lang::Ru, Text::Quit) => "Выход",
        (Lang::En, Text::TooltipPaused) => return format!("{product} (paused)"),
        (Lang::Ru, Text::TooltipPaused) => return format!("{product} (запись на паузе)"),
        (Lang::En, Text::BreakWindowTitle) => "Break",
        (Lang::Ru, Text::BreakWindowTitle) => "Перерыв",
    };
    s.to_string()
}

/// The tray tooltip: the product name, plus a note while paused.
pub fn tooltip(lang: Lang, paused: bool) -> String {
    if paused {
        text(lang, Text::TooltipPaused)
    } else {
        crate::PRODUCT_NAME.to_string()
    }
}

/// The pause/resume item for the current recording state.
pub fn toggle_text(lang: Lang, tracking_enabled: bool) -> String {
    text(
        lang,
        if tracking_enabled {
            Text::PauseTracking
        } else {
            Text::ResumeTracking
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolution() {
        assert_eq!(LanguagePref::En.resolve(Some("ru-RU")), Lang::En);
        assert_eq!(LanguagePref::Ru.resolve(None), Lang::Ru);
        assert_eq!(LanguagePref::System.resolve(Some("ru-RU")), Lang::Ru);
        assert_eq!(LanguagePref::System.resolve(Some("ru_RU.UTF-8")), Lang::Ru);
        assert_eq!(LanguagePref::System.resolve(Some("RU")), Lang::Ru);
        assert_eq!(LanguagePref::System.resolve(Some("de-DE")), Lang::En);
        assert_eq!(LanguagePref::System.resolve(Some("rus")), Lang::En);
        assert_eq!(LanguagePref::System.resolve(None), Lang::En);
    }

    #[test]
    fn parse_and_file_values() {
        assert_eq!(LanguagePref::parse(" RU "), Some(LanguagePref::Ru));
        assert_eq!(LanguagePref::parse("system"), Some(LanguagePref::System));
        assert_eq!(LanguagePref::parse("de"), None);
        let p: LanguagePref = serde_json::from_str("\"ru\"").unwrap();
        assert_eq!(p, LanguagePref::Ru);
        let unknown: LanguagePref = serde_json::from_str("\"klingon\"").unwrap();
        assert_eq!(unknown, LanguagePref::System);
        assert_eq!(serde_json::to_string(&LanguagePref::En).unwrap(), "\"en\"");
    }

    #[test]
    fn tray_titles_in_both_languages() {
        assert_eq!(text(Lang::En, Text::Open), "Open LogAgent Community");
        assert_eq!(text(Lang::Ru, Text::Open), "Открыть LogAgent Community");
        assert_eq!(toggle_text(Lang::En, true), "Pause tracking");
        assert_eq!(toggle_text(Lang::En, false), "Resume tracking");
        assert_eq!(toggle_text(Lang::Ru, true), "Приостановить запись");
        assert_eq!(toggle_text(Lang::Ru, false), "Возобновить запись");
        assert_eq!(text(Lang::Ru, Text::Quit), "Выход");
        assert_eq!(tooltip(Lang::En, false), "LogAgent Community");
        assert_eq!(
            tooltip(Lang::Ru, true),
            "LogAgent Community (запись на паузе)"
        );
        // Every text exists and differs between the languages.
        for key in [
            Text::PauseTracking,
            Text::ResumeTracking,
            Text::StartWithSystem,
            Text::BreakNow,
            Text::DoNotDisturb,
            Text::Quit,
            Text::BreakWindowTitle,
        ] {
            let (en, ru) = (text(Lang::En, key), text(Lang::Ru, key));
            assert!(!en.is_empty() && !ru.is_empty());
            assert_ne!(en, ru, "{key:?}");
        }
    }
}
