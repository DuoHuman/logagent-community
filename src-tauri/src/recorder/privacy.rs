//! What never gets recorded: this application's own windows, apps the user
//! ignores, and titles/URLs the user masks.

use super::segment::WindowSample;
use crate::config::PrivacyConfig;
use crate::db::categories::app_key;

/// Compact form of a name: lowercase ASCII letters and digits only, after
/// dropping the directory and `.exe` / `.app`. `LogAgent Community.exe`,
/// `logagent-community` and `/usr/bin/logagent-community` all become
/// `logagentcommunity`.
fn compact(value: &str) -> String {
    app_key(value)
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect()
}

/// Compact names of this application's binaries (cargo bin and bundle).
const OWN_NAMES: [&str; 1] = ["logagentcommunity"];

/// True for this application's own windows. Only this edition is matched:
/// any other program, including other LogAgent editions, is recorded as an
/// ordinary application.
pub fn is_own_window(app: &str, exe_path: Option<&str>, title: Option<&str>) -> bool {
    if OWN_NAMES.contains(&compact(app).as_str())
        || exe_path
            .map(|p| OWN_NAMES.contains(&compact(p).as_str()))
            .unwrap_or(false)
    {
        return true;
    }
    // Our UI renders inside a WebView host process; there the window
    // caption is the only clue.
    let host_is_webview = app_key(app).contains("webview");
    host_is_webview
        && title
            .map(|t| t.trim().eq_ignore_ascii_case(crate::PRODUCT_NAME))
            .unwrap_or(false)
}

#[derive(Debug, Clone, Default)]
pub struct PrivacyFilter {
    record_titles: bool,
    record_urls: bool,
    ignored: Vec<String>,
    masked: Vec<String>,
}

impl PrivacyFilter {
    pub fn new(cfg: &PrivacyConfig) -> Self {
        let keys = |list: &[String]| -> Vec<String> {
            list.iter()
                .map(|s| app_key(s))
                .filter(|s| !s.is_empty())
                .collect()
        };
        Self {
            record_titles: cfg.record_window_titles,
            record_urls: cfg.record_urls,
            ignored: keys(&cfg.ignored_apps),
            masked: keys(&cfg.masked_title_apps),
        }
    }

    pub fn records_titles(&self) -> bool {
        self.record_titles
    }

    pub fn records_urls(&self) -> bool {
        self.record_urls
    }

    fn listed(list: &[String], w: &WindowSample) -> bool {
        let app = app_key(&w.app);
        let exe = w.exe_path.as_deref().map(app_key);
        list.iter()
            .any(|k| *k == app || exe.as_deref() == Some(k.as_str()))
    }

    /// `None` when the window must not be recorded at all.
    pub fn apply(&self, mut w: WindowSample) -> Option<WindowSample> {
        if is_own_window(&w.app, w.exe_path.as_deref(), w.title.as_deref()) {
            return None;
        }
        if Self::listed(&self.ignored, &w) {
            return None;
        }
        if !self.record_titles || Self::listed(&self.masked, &w) {
            w.title = None;
        }
        if !self.record_urls {
            w.url = None;
        }
        if w.title.as_deref().map(str::is_empty).unwrap_or(false) {
            w.title = None;
        }
        Some(w)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(app: &str, exe: Option<&str>, title: &str) -> WindowSample {
        WindowSample {
            app: app.into(),
            exe_path: exe.map(Into::into),
            process_id: Some(1),
            title: Some(title.into()),
            url: Some("https://example.org/a".into()),
            domain: Some("example.org".into()),
        }
    }

    #[test]
    fn own_windows_are_dropped() {
        let f = PrivacyFilter::new(&PrivacyConfig::default());
        assert!(f.apply(w("logagent-community.exe", None, "x")).is_none());
        assert!(f
            .apply(w(
                "Application",
                Some(r"C:\Apps\LogAgent Community.exe"),
                "x"
            ))
            .is_none());
        assert!(f
            .apply(w("msedgewebview2.exe", None, "LogAgent Community"))
            .is_none());
    }

    #[test]
    fn other_programs_with_similar_names_are_kept() {
        let f = PrivacyFilter::new(&PrivacyConfig::default());
        // A different LogAgent edition is an ordinary app here.
        assert!(f.apply(w("LogAgent.exe", None, "Dashboard")).is_some());
        // An editor showing a folder called "LogAgent Community".
        assert!(f.apply(w("code.exe", None, "LogAgent Community")).is_some());
        assert!(f.apply(w("catalogagent.exe", None, "x")).is_some());
    }

    #[test]
    fn ignored_apps_are_dropped_by_name_or_exe() {
        let cfg = PrivacyConfig {
            ignored_apps: vec!["KeePassXC.exe".into(), "secret".into()],
            ..PrivacyConfig::default()
        };
        let f = PrivacyFilter::new(&cfg);
        assert!(f.apply(w("keepassxc", None, "db")).is_none());
        assert!(f
            .apply(w("Application", Some("/opt/secret"), "x"))
            .is_none());
        assert!(f.apply(w("code", None, "x")).is_some());
    }

    #[test]
    fn masking_removes_titles_and_urls() {
        let cfg = PrivacyConfig {
            masked_title_apps: vec!["telegram".into()],
            record_urls: false,
            ..PrivacyConfig::default()
        };
        let f = PrivacyFilter::new(&cfg);
        let out = f.apply(w("Telegram.exe", None, "Chat with Bob")).unwrap();
        assert_eq!(out.title, None);
        assert_eq!(out.url, None);
        assert_eq!(out.domain.as_deref(), Some("example.org"));
        let out = f.apply(w("code.exe", None, "main.rs")).unwrap();
        assert_eq!(out.title.as_deref(), Some("main.rs"));

        let f = PrivacyFilter::new(&PrivacyConfig {
            record_window_titles: false,
            ..PrivacyConfig::default()
        });
        assert_eq!(f.apply(w("code.exe", None, "main.rs")).unwrap().title, None);
    }
}
