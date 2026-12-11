//! End to end over real TCP: a browser-extension heartbeat sent to the
//! ActivityWatch-compatible server ends up as a site in `get_basic_usage`
//! and `get_timeline`.
//!
//! The recorder attaches a reported tab only to a browser window in front
//! (see `recorder::web::attach`), so the test feeds the tracker a browser
//! window sample the same way the recorder thread does.

use logagent_community::aw_server::{self, AwState};
use logagent_community::config::{PrivacyConfig, TrackingConfig};
use logagent_community::db::categories::RuleSet;
use logagent_community::db::Database;
use logagent_community::recorder::segment::{Tick, Tracker, TrackerConfig, WindowSample};
use logagent_community::recorder::{persist, web, Recorder};
use logagent_community::time::now_ms;
use std::sync::Arc;

#[test]
fn heartbeat_over_http_shows_the_site_in_usage_and_timeline() {
    let dir = tempfile::tempdir().unwrap();
    let db = Arc::new(Database::open(&dir.path().join("test.db")).unwrap());
    let recorder = Recorder::new(
        db.clone(),
        TrackingConfig::default(),
        &PrivacyConfig::default(),
    );

    // A real listener on a free port, stopped at the end.
    let listener = aw_server::bind(0).unwrap();
    let port = listener.local_addr().unwrap().port();
    let state = AwState {
        db: db.clone(),
        recorder: Some(recorder.clone()),
        hostname: "test-host".into(),
    };
    let (stop, stopped) = tokio::sync::oneshot::channel();
    let server = std::thread::spawn(move || {
        tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(aw_server::serve_until(listener, state, stopped))
    });

    let body = format!(
        r#"{{"timestamp":"{}","duration":0,"data":{{"url":"https://www.Example.org/docs?q=1","title":"Docs","audible":false,"incognito":false,"tabCount":3}}}}"#,
        chrono::Utc::now().to_rfc3339()
    );
    let url = format!(
        "http://127.0.0.1:{port}/api/0/buckets/aw-watcher-web-chrome_test-host/heartbeat?pulsetime=60"
    );
    // A freshly built test binary can have its first connection refused
    // for a moment on Windows (security scan); retry a few times.
    let mut attempt = 0;
    let resp = loop {
        match ureq::post(&url)
            .set("Content-Type", "application/json")
            .send_string(&body)
        {
            Ok(r) => break r,
            Err(ureq::Error::Transport(e)) if attempt < 10 => {
                attempt += 1;
                eprintln!("heartbeat attempt {attempt}: {e}");
                std::thread::sleep(std::time::Duration::from_millis(300));
            }
            Err(e) => panic!("heartbeat not accepted: {e}"),
        }
    };
    assert_eq!(resp.status(), 200);

    let tab = recorder
        .latest_web_tab()
        .expect("the server passed the tab on");
    assert_eq!(tab.domain.as_deref(), Some("example.org"));

    // One minute of a browser in front, as the recorder thread samples it.
    let start = now_ms();
    let browser = WindowSample {
        app: "chrome.exe".into(),
        exe_path: None,
        process_id: None,
        title: Some("Docs - Google Chrome".into()),
        url: None,
        domain: None,
    };
    let mut tracker = Tracker::new(TrackerConfig::new(180, 300, 1000));
    let mut closed = Vec::new();
    for s in 0..=60 {
        let now = start + s * 1000;
        let window = web::attach(browser.clone(), Some(&tab), now);
        closed.extend(tracker.tick(Tick {
            now_ms: now,
            window: Some(window),
            idle_ms: 0,
            locked: false,
        }));
    }
    closed.extend(tracker.flush(start + 61_000));
    let rules = RuleSet::load(&db).unwrap();
    assert!(persist(&db, &rules, closed) > 0);

    let (from, to) = (start - 1000, start + 120_000);
    let usage = db.get_basic_usage(from, to).unwrap();
    let site = usage
        .by_domain
        .iter()
        .find(|d| d.domain == "example.org")
        .expect("the site is in get_basic_usage");
    assert!(site.duration_ms >= 59_000, "{site:?}");

    let timeline = db.get_timeline(None, from, to, None).unwrap();
    assert!(
        timeline
            .sessions
            .iter()
            .any(|s| s.domain.as_deref() == Some("example.org")),
        "{:?}",
        timeline.sessions
    );

    let _ = stop.send(());
    server.join().unwrap().unwrap();
    // The port is free again once the server stopped.
    assert!(aw_server::bind(port).is_ok());
}

#[test]
fn a_held_port_is_reported_as_unavailable() {
    let held = aw_server::bind(0).unwrap();
    let port = held.local_addr().unwrap().port();
    let err = aw_server::bind(port).unwrap_err();
    assert!(aw_server::port_unavailable(&err), "{err:?}");
}
