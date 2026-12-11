//! The recorder: one background thread that polls the OS once per
//! `poll_interval_ms`, feeds the pure [`segment::Tracker`] and writes what it
//! closes.
//!
//! Signals used, and nothing else:
//! * the active window (application, executable path, title) by polling;
//! * OS idle time (time since the last keyboard/mouse input) for away;
//! * whether the session is locked;
//! * the latest browser tab reported by the ActivityWatch extension.
//!
//! No keyboard or mouse hooks, no input counting, no screenshots.

pub mod afk;
pub mod platform;
pub mod privacy;
pub mod segment;
pub mod web;

use crate::config::{PrivacyConfig, TrackingConfig};
use crate::db::activity::{LiveSnapshot, OpenSegment};
use crate::db::categories::RuleSet;
use crate::db::events::AppEventRow;
use crate::db::Database;
use privacy::PrivacyFilter;
use segment::{Closed, Tick, Tracker, TrackerConfig, WindowSample};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;
use web::WebTab;

/// Snapshot for the UI and the tray.
#[derive(Debug, Clone, Default, Serialize)]
pub struct RecorderStatus {
    pub platform_supported: bool,
    pub paused: bool,
    pub away: bool,
    pub current_app: Option<String>,
    pub current_since: Option<i64>,
    pub fullscreen: bool,
}

struct Settings {
    tracking: TrackingConfig,
    privacy: PrivacyFilter,
}

struct Shared {
    db: Arc<Database>,
    paused: AtomicBool,
    stop: AtomicBool,
    settings: Mutex<Settings>,
    rules: Mutex<RuleSet>,
    web_tab: Mutex<Option<WebTab>>,
    status: Mutex<RecorderStatus>,
    live: Mutex<LiveSnapshot>,
}

/// Cheap to clone; all clones talk to the same thread.
#[derive(Clone)]
pub struct Recorder {
    shared: Arc<Shared>,
    thread: Arc<Mutex<Option<JoinHandle<()>>>>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl Recorder {
    pub fn new(db: Arc<Database>, tracking: TrackingConfig, privacy: &PrivacyConfig) -> Self {
        let rules = RuleSet::load(&db).unwrap_or_else(|err| {
            log::error!("recorder: cannot load category rules: {err}");
            RuleSet::default()
        });
        let paused = !tracking.enabled;
        Self {
            shared: Arc::new(Shared {
                db,
                paused: AtomicBool::new(paused),
                stop: AtomicBool::new(false),
                settings: Mutex::new(Settings {
                    tracking,
                    privacy: PrivacyFilter::new(privacy),
                }),
                rules: Mutex::new(rules),
                web_tab: Mutex::new(None),
                status: Mutex::new(RecorderStatus {
                    platform_supported: platform::SUPPORTED,
                    paused,
                    ..RecorderStatus::default()
                }),
                live: Mutex::new(LiveSnapshot {
                    paused,
                    ..LiveSnapshot::default()
                }),
            }),
            thread: Arc::new(Mutex::new(None)),
        }
    }

    pub fn start(&self) {
        let mut slot = lock(&self.thread);
        if slot.is_some() {
            return;
        }
        if !platform::SUPPORTED {
            log::warn!("recorder: active-window capture is not implemented on this platform yet");
        }
        let shared = self.shared.clone();
        *slot = Some(
            std::thread::Builder::new()
                .name("recorder".into())
                .spawn(move || run(shared))
                .expect("spawn recorder thread"),
        );
    }

    /// Stop the thread and write the open segment. Blocks for at most about
    /// one poll interval.
    pub fn shutdown(&self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = lock(&self.thread).take() {
            let _ = handle.join();
        }
    }

    pub fn set_paused(&self, paused: bool) {
        self.shared.paused.store(paused, Ordering::SeqCst);
        lock(&self.shared.status).paused = paused;
    }

    pub fn is_paused(&self) -> bool {
        self.shared.paused.load(Ordering::SeqCst)
    }

    pub fn update_settings(&self, tracking: TrackingConfig, privacy: &PrivacyConfig) {
        let mut s = lock(&self.shared.settings);
        s.tracking = tracking;
        s.privacy = PrivacyFilter::new(privacy);
    }

    /// (record window titles, record full URLs) as currently set.
    pub fn privacy_flags(&self) -> (bool, bool) {
        let s = lock(&self.shared.settings);
        (s.privacy.records_titles(), s.privacy.records_urls())
    }

    /// Re-read category rules after the user changed them.
    pub fn reload_rules(&self) {
        match RuleSet::load(&self.shared.db) {
            Ok(rules) => *lock(&self.shared.rules) = rules,
            Err(err) => log::error!("recorder: cannot reload rules: {err}"),
        }
    }

    /// Called by the AW server for every browser-extension heartbeat.
    pub fn report_web_tab(&self, tab: WebTab) {
        *lock(&self.shared.web_tab) = Some(tab);
    }

    /// The last tab reported by the browser extension.
    pub fn latest_web_tab(&self) -> Option<WebTab> {
        lock(&self.shared.web_tab).clone()
    }

    pub fn status(&self) -> RecorderStatus {
        lock(&self.shared.status).clone()
    }

    /// What is recorded but not written yet: the open segment and the away
    /// period in progress. Queries add it so the newest minutes show up
    /// before the next write.
    pub fn live(&self) -> LiveSnapshot {
        let mut live = lock(&self.shared.live).clone();
        live.paused = self.is_paused();
        if live.paused {
            live.open = None;
            live.away_since = None;
        }
        live
    }
}

/// Snapshot of the tracker after a tick at `now`.
pub fn live_snapshot(tracker: &Tracker, rules: &RuleSet, now: i64, paused: bool) -> LiveSnapshot {
    LiveSnapshot {
        open: tracker.current().map(|(started_at, w)| {
            let class = rules.classify_window(
                &w.app,
                w.exe_path.as_deref(),
                w.title.as_deref(),
                w.domain.as_deref(),
            );
            OpenSegment {
                started_at,
                last_seen_at: now.max(started_at),
                app: w.app.clone(),
                exe_path: w.exe_path.clone(),
                window_title: w.title.clone(),
                url: w.url.clone(),
                domain: w.domain.clone(),
                category_id: class.category_id,
                productivity_score: class.productivity_score,
            }
        }),
        away_since: tracker.away_since(),
        taken_at: now,
        paused,
    }
}

fn tracker_config(t: &TrackingConfig) -> TrackerConfig {
    TrackerConfig::new(
        t.afk_threshold_secs,
        t.flush_interval_secs,
        t.poll_interval_ms,
    )
}

fn sample(shared: &Shared, privacy: &PrivacyFilter, now: i64) -> Tick {
    let window = platform::foreground_window()
        .map(|raw| WindowSample {
            app: raw.app,
            exe_path: raw.exe_path,
            process_id: raw.process_id,
            title: Some(raw.title),
            url: None,
            domain: None,
        })
        .map(|w| web::attach(w, lock(&shared.web_tab).as_ref(), now))
        .and_then(|w| privacy.apply(w));
    Tick {
        now_ms: now,
        window,
        idle_ms: platform::idle_ms().unwrap_or(0),
        locked: platform::session_locked(),
    }
}

/// Write closed spans; returns how many rows were stored.
pub fn persist(db: &Database, rules: &RuleSet, closed: Vec<Closed>) -> usize {
    let mut written = 0;
    for c in closed {
        let result = match c {
            Closed::Activity {
                started_at,
                ended_at,
                window,
            } => {
                let class = rules.classify_window(
                    &window.app,
                    window.exe_path.as_deref(),
                    window.title.as_deref(),
                    window.domain.as_deref(),
                );
                db.insert_app_event(&AppEventRow {
                    started_at,
                    ended_at,
                    app: window.app,
                    exe_path: window.exe_path,
                    process_id: window.process_id,
                    window_title: window.title,
                    url: window.url,
                    domain: window.domain,
                    category_id: class.category_id,
                    productivity_score: class.productivity_score,
                })
            }
            Closed::Away {
                started_at,
                ended_at,
            } => db.insert_afk_session(started_at, ended_at),
        };
        match result {
            Ok(Some(_)) => written += 1,
            Ok(None) => {}
            Err(err) => log::error!("recorder: write failed: {err}"),
        }
    }
    written
}

fn run(shared: Arc<Shared>) {
    let mut tracker = {
        let s = lock(&shared.settings);
        Tracker::new(tracker_config(&s.tracking))
    };
    log::info!("recorder: started");
    loop {
        let now = crate::time::now_ms();
        let (poll_ms, closed) = {
            let s = lock(&shared.settings);
            tracker.set_config(tracker_config(&s.tracking));
            let poll_ms = s.tracking.poll_interval_ms;
            if shared.stop.load(Ordering::SeqCst) {
                let closed = tracker.flush(now);
                drop(s);
                persist(&shared.db, &lock(&shared.rules), closed);
                break;
            }
            if shared.paused.load(Ordering::SeqCst) {
                (poll_ms, tracker.flush(now))
            } else {
                let tick = sample(&shared, &s.privacy, now);
                (poll_ms, tracker.tick(tick))
            }
        };
        if !closed.is_empty() {
            persist(&shared.db, &lock(&shared.rules), closed);
        }
        {
            let mut st = lock(&shared.status);
            st.away = tracker.is_away();
            st.current_app = tracker.current().map(|(_, w)| w.app.clone());
            st.current_since = tracker.current().map(|(s, _)| s);
            st.fullscreen = platform::foreground_is_fullscreen();
        }
        {
            let snapshot = live_snapshot(
                &tracker,
                &lock(&shared.rules),
                now,
                shared.paused.load(Ordering::SeqCst),
            );
            *lock(&shared.live) = snapshot;
        }
        // Sleep in short steps so shutdown is quick.
        let mut left = poll_ms;
        while left > 0 && !shared.stop.load(Ordering::SeqCst) {
            let step = left.min(200);
            std::thread::sleep(Duration::from_millis(step));
            left -= step;
        }
    }
    log::info!("recorder: stopped");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_snapshot_shows_the_open_segment_before_it_is_written() {
        let db = Database::open_in_memory().unwrap();
        let rules = RuleSet::load(&db).unwrap();
        let mut tracker = Tracker::new(TrackerConfig::new(180, 300, 1000));
        let window = WindowSample {
            app: "Code.exe".into(),
            exe_path: None,
            process_id: None,
            title: Some("main.rs".into()),
            url: None,
            domain: None,
        };
        for t in 0..=60 {
            let closed = tracker.tick(Tick {
                now_ms: 1_000_000 + t * 1000,
                window: Some(window.clone()),
                idle_ms: 0,
                locked: false,
            });
            assert!(closed.is_empty());
        }
        let now = 1_060_000;
        let live = live_snapshot(&tracker, &rules, now, false);
        let open = live.open.clone().unwrap();
        assert_eq!((open.started_at, open.last_seen_at), (1_000_000, now));
        assert_eq!(open.category_id, Some(1));
        // Nothing is stored yet, but usage and the timeline see a minute.
        assert_eq!(db.get_basic_usage(0, 2_000_000).unwrap().active_ms, 0);
        let u = db.get_basic_usage_live(Some(&live), 0, 2_000_000).unwrap();
        assert_eq!(u.active_ms, 60_000);
        let t = db.get_timeline(Some(&live), 0, 2_000_000, None).unwrap();
        assert_eq!(t.sessions.len(), 1);
        assert!(t.sessions[0].live);

        // Going away: the away period in progress is visible too.
        // (The last input was 190 s ago; the away period starts no earlier
        // than the open segment.)
        tracker.tick(Tick {
            now_ms: 1_061_000,
            window: Some(window),
            idle_ms: 190_000,
            locked: false,
        });
        let live = live_snapshot(&tracker, &rules, 1_061_000, false);
        assert!(live.open.is_none());
        assert_eq!(live.away_since, Some(1_000_000));
    }

    #[test]
    fn persist_classifies_at_write_time() {
        let db = Database::open_in_memory().unwrap();
        let rules = RuleSet::load(&db).unwrap();
        let window = WindowSample {
            app: "chrome.exe".into(),
            exe_path: Some(r"C:\Program Files\Google\Chrome\Application\chrome.exe".into()),
            process_id: Some(42),
            title: Some("Video".into()),
            url: Some("https://www.youtube.com/watch?v=1".into()),
            domain: Some("youtube.com".into()),
        };
        let n = persist(
            &db,
            &rules,
            vec![
                Closed::Activity {
                    started_at: 1_000,
                    ended_at: 61_000,
                    window,
                },
                Closed::Away {
                    started_at: 61_000,
                    ended_at: 241_000,
                },
            ],
        );
        assert_eq!(n, 2);
        let (cat, score, domain, pid): (i64, f64, String, i64) = db
            .conn()
            .query_row(
                "SELECT category_id, productivity_score, domain, process_id FROM app_events",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap();
        assert_eq!(cat, 9);
        assert_eq!(score, 0.0);
        assert_eq!(domain, "youtube.com");
        assert_eq!(pid, 42);
        let u = db.get_basic_usage(0, 1_000_000).unwrap();
        assert_eq!(u.active_ms, 60_000);
        assert_eq!(u.afk_ms, 180_000);
    }
}
