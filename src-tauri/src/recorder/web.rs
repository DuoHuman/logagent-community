//! URL and domain of the active browser tab.
//!
//! LogAgent Community does not read URLs out of browser window titles. The
//! only source is the ActivityWatch browser extension (aw-watcher-web),
//! which sends heartbeats to the local AW-compatible server. The latest tab
//! it reported is attached to the recorded segment when:
//! * the active window belongs to a known browser, and
//! * the report is recent (`FRESH_FOR_MS`), and
//! * the tab is not incognito.
//!
//! A change of URL or domain splits the segment like a title change does.

use super::segment::WindowSample;
use crate::db::categories::app_key;

/// A tab report older than this is not attached.
pub const FRESH_FOR_MS: i64 = 90_000;

/// Executable names (lowercase, no `.exe`) treated as browsers.
const BROWSERS: &[&str] = &[
    "chrome",
    "chromium",
    "msedge",
    "firefox",
    "brave",
    "opera",
    "opera_gx",
    "vivaldi",
    "safari",
    "arc",
    "librewolf",
    "waterfox",
    "floorp",
    "zen",
];

pub fn is_browser(app: &str, exe_path: Option<&str>) -> bool {
    BROWSERS.contains(&app_key(app).as_str())
        || exe_path
            .map(|p| BROWSERS.contains(&app_key(p).as_str()))
            .unwrap_or(false)
}

/// Host of an http(s) URL, lowercase, without a leading `www.`.
pub fn domain_of(url: &str) -> Option<String> {
    let parsed = url::Url::parse(url.trim()).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    let host = parsed.host_str()?.trim_end_matches('.').to_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host).to_string();
    (!host.is_empty()).then_some(host)
}

#[derive(Debug, Clone, PartialEq)]
pub struct WebTab {
    pub url: String,
    pub domain: Option<String>,
    pub incognito: bool,
    pub received_at_ms: i64,
}

impl WebTab {
    /// Build from an aw-watcher-web heartbeat payload.
    pub fn from_heartbeat(data: &serde_json::Value, received_at_ms: i64) -> Option<Self> {
        let url = data.get("url")?.as_str()?.to_string();
        Some(Self {
            domain: domain_of(&url),
            incognito: data
                .get("incognito")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
            url,
            received_at_ms,
        })
    }
}

/// Apply the privacy switches to a browser-extension event before it is
/// stored: without full URLs only `scheme://host/` is kept, without window
/// titles the tab title is removed.
pub fn scrub_event_data(data: &mut serde_json::Value, record_titles: bool, record_urls: bool) {
    let Some(obj) = data.as_object_mut() else {
        return;
    };
    if !record_titles {
        obj.remove("title");
    }
    if !record_urls {
        let origin = obj
            .get("url")
            .and_then(|v| v.as_str())
            .and_then(|u| url::Url::parse(u.trim()).ok())
            .and_then(|u| Some(format!("{}://{}/", u.scheme(), u.host_str()?)));
        match origin {
            Some(o) => {
                obj.insert("url".into(), serde_json::Value::String(o));
            }
            None => {
                obj.remove("url");
            }
        }
    }
}

/// Attach the latest tab to a browser window sample.
pub fn attach(mut window: WindowSample, tab: Option<&WebTab>, now_ms: i64) -> WindowSample {
    window.url = None;
    window.domain = None;
    if let Some(tab) = tab {
        let fresh =
            now_ms - tab.received_at_ms <= FRESH_FOR_MS && now_ms >= tab.received_at_ms - 5_000;
        if fresh && !tab.incognito && is_browser(&window.app, window.exe_path.as_deref()) {
            window.url = Some(tab.url.clone());
            window.domain = tab.domain.clone();
        }
    }
    window
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrub_keeps_only_what_the_switches_allow() {
        let full = serde_json::json!({"url": "https://example.org/a/b?q=1", "title": "Secret", "incognito": false});
        let mut d = full.clone();
        scrub_event_data(&mut d, true, true);
        assert_eq!(d, full);
        scrub_event_data(&mut d, false, false);
        assert_eq!(
            d,
            serde_json::json!({"url": "https://example.org/", "incognito": false})
        );
        let mut bad = serde_json::json!({"url": "not a url"});
        scrub_event_data(&mut bad, true, false);
        assert_eq!(bad, serde_json::json!({}));
    }
    use serde_json::json;

    fn chrome() -> WindowSample {
        WindowSample {
            app: "chrome.exe".into(),
            exe_path: None,
            process_id: None,
            title: Some("GitHub - Google Chrome".into()),
            url: None,
            domain: None,
        }
    }

    #[test]
    fn domain_parsing() {
        assert_eq!(
            domain_of("https://www.GitHub.com/a?b").as_deref(),
            Some("github.com")
        );
        assert_eq!(domain_of("http://docs.rs/x").as_deref(), Some("docs.rs"));
        assert_eq!(domain_of("chrome://newtab/"), None);
        assert_eq!(domain_of("not a url"), None);
    }

    #[test]
    fn fresh_tab_is_attached_to_a_browser_only() {
        let tab =
            WebTab::from_heartbeat(&json!({"url": "https://github.com/x", "title": "t"}), 1_000)
                .unwrap();
        let w = attach(chrome(), Some(&tab), 2_000);
        assert_eq!(w.domain.as_deref(), Some("github.com"));
        assert_eq!(w.url.as_deref(), Some("https://github.com/x"));

        let mut editor = chrome();
        editor.app = "code.exe".into();
        let w = attach(editor, Some(&tab), 2_000);
        assert_eq!(w.domain, None);
    }

    #[test]
    fn stale_or_incognito_tab_is_not_attached() {
        let tab = WebTab::from_heartbeat(&json!({"url": "https://github.com/"}), 0).unwrap();
        assert_eq!(attach(chrome(), Some(&tab), FRESH_FOR_MS + 1).domain, None);
        let tab =
            WebTab::from_heartbeat(&json!({"url": "https://github.com/", "incognito": true}), 0)
                .unwrap();
        assert_eq!(attach(chrome(), Some(&tab), 10).domain, None);
    }

    #[test]
    fn no_url_is_ever_taken_from_the_title() {
        let w = attach(chrome(), None, 0);
        assert_eq!(w.url, None);
        assert_eq!(w.domain, None);
    }
}
