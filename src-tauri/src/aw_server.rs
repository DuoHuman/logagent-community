//! A small ActivityWatch-compatible HTTP API on 127.0.0.1, so the official
//! ActivityWatch watchers (above all the browser extension aw-watcher-web)
//! can report to LogAgent Community.
//!
//! Implemented: `GET /health`, `GET /api/0/info`, bucket list/get/create/
//! delete, event list/insert, and heartbeats with pulsetime merging.
//!
//! Browser-extension heartbeats are stored as AW events and, in addition,
//! hand the current tab to the recorder, which attaches its URL and domain
//! to the active browser segment (see `recorder::web`).
//!
//! The server listens on loopback only. Requests whose `Host` header is not
//! a loopback name are refused (protection against DNS rebinding), and CORS
//! is limited to browser-extension and loopback origins.

use crate::db::aw::{AwBucket, AwEvent};
use crate::db::Database;
use crate::recorder::web::WebTab;
use crate::recorder::Recorder;
use axum::extract::{Path, Query, Request, State};
use axum::http::{header, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use chrono::{DateTime, NaiveDateTime, SecondsFormat, TimeZone, Utc};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;
use tower_http::cors::{AllowOrigin, CorsLayer};

#[derive(Clone)]
pub struct AwState {
    pub db: Arc<Database>,
    pub recorder: Option<Recorder>,
    pub hostname: String,
}

type ApiResult = Result<Response, (StatusCode, Json<Value>)>;

fn err(status: StatusCode, message: impl Into<String>) -> (StatusCode, Json<Value>) {
    (status, Json(json!({ "message": message.into() })))
}

fn db_err(e: rusqlite::Error) -> (StatusCode, Json<Value>) {
    log::error!("aw: database error: {e}");
    err(StatusCode::INTERNAL_SERVER_ERROR, "database error")
}

fn iso(ms: i64) -> String {
    Utc.timestamp_millis_opt(ms)
        .single()
        .unwrap_or_else(Utc::now)
        .to_rfc3339_opts(SecondsFormat::Micros, false)
}

/// Accepts RFC 3339, a naive ISO date-time (taken as UTC), or a number of
/// seconds / milliseconds since the epoch.
pub fn parse_timestamp(value: &Value) -> Option<i64> {
    match value {
        Value::String(s) => {
            let s = s.trim();
            if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
                return Some(dt.timestamp_millis());
            }
            for fmt in ["%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%d %H:%M:%S%.f"] {
                if let Ok(naive) = NaiveDateTime::parse_from_str(s, fmt) {
                    return Some(naive.and_utc().timestamp_millis());
                }
            }
            None
        }
        Value::Number(n) => {
            let v = n.as_f64()?;
            Some(if v > 10_000_000_000.0 {
                v as i64
            } else {
                (v * 1000.0) as i64
            })
        }
        _ => None,
    }
}

fn bucket_json(b: &AwBucket) -> Value {
    json!({
        "id": b.id,
        "name": Value::Null,
        "type": b.bucket_type,
        "client": b.client,
        "hostname": b.hostname,
        "created": iso(b.created_at),
        "data": {},
    })
}

fn event_json(e: &AwEvent) -> Value {
    json!({
        "id": e.id,
        "timestamp": iso(e.timestamp_ms),
        "duration": e.duration_s,
        "data": e.data,
    })
}

fn event_from_json(v: &Value) -> Option<AwEvent> {
    let timestamp_ms = parse_timestamp(v.get("timestamp")?)?;
    Some(AwEvent {
        id: None,
        timestamp_ms,
        duration_s: v
            .get("duration")
            .and_then(Value::as_f64)
            .unwrap_or(0.0)
            .max(0.0),
        data: v.get("data").cloned().unwrap_or_else(|| json!({})),
    })
}

/// Browser events follow the same privacy switches as recorded windows.
fn scrub(state: &AwState, event: &mut AwEvent) {
    if let Some(recorder) = &state.recorder {
        let (titles, urls) = recorder.privacy_flags();
        crate::recorder::web::scrub_event_data(&mut event.data, titles, urls);
    }
}

fn is_web_bucket(bucket_id: &str, bucket_type: &str) -> bool {
    bucket_type == "web.tab.current" || bucket_id.starts_with("aw-watcher-web")
}

fn guess_bucket_type(data: &Value) -> &'static str {
    if data.get("url").is_some() {
        "web.tab.current"
    } else if data.get("status").is_some() {
        "afkstatus"
    } else if data.get("app").is_some() {
        "currentwindow"
    } else {
        "unknown"
    }
}

async fn health() -> Json<Value> {
    Json(json!({ "status": "ok" }))
}

async fn info(State(state): State<AwState>) -> Json<Value> {
    Json(json!({
        "hostname": state.hostname,
        "version": format!("v{} (LogAgent Community)", env!("CARGO_PKG_VERSION")),
        "testing": false,
        "device_id": format!("logagent-community-{}", state.hostname),
    }))
}

async fn list_buckets(State(state): State<AwState>) -> ApiResult {
    let buckets = state.db.aw_buckets().map_err(db_err)?;
    let map: serde_json::Map<String, Value> = buckets
        .iter()
        .map(|b| (b.id.clone(), bucket_json(b)))
        .collect();
    Ok(Json(Value::Object(map)).into_response())
}

async fn get_bucket(State(state): State<AwState>, Path(id): Path<String>) -> ApiResult {
    match state.db.aw_bucket(&id).map_err(db_err)? {
        Some(b) => Ok(Json(bucket_json(&b)).into_response()),
        None => Err(err(
            StatusCode::NOT_FOUND,
            format!("There's no bucket named {id}"),
        )),
    }
}

#[derive(Deserialize)]
struct CreateBucket {
    #[serde(rename = "type")]
    bucket_type: Option<String>,
    client: Option<String>,
    hostname: Option<String>,
}

async fn create_bucket(
    State(state): State<AwState>,
    Path(id): Path<String>,
    Json(body): Json<CreateBucket>,
) -> ApiResult {
    let created = state
        .db
        .aw_create_bucket(
            &id,
            body.bucket_type.as_deref().unwrap_or("unknown"),
            body.client.as_deref().unwrap_or("unknown"),
            body.hostname.as_deref().unwrap_or(&state.hostname),
        )
        .map_err(db_err)?;
    if created {
        Ok(StatusCode::OK.into_response())
    } else {
        // ActivityWatch answers 304 when the bucket already exists.
        Ok(StatusCode::NOT_MODIFIED.into_response())
    }
}

async fn delete_bucket(State(state): State<AwState>, Path(id): Path<String>) -> ApiResult {
    if state.db.aw_delete_bucket(&id).map_err(db_err)? {
        Ok(StatusCode::OK.into_response())
    } else {
        Err(err(
            StatusCode::NOT_FOUND,
            format!("There's no bucket named {id}"),
        ))
    }
}

#[derive(Deserialize)]
struct EventsQuery {
    start: Option<String>,
    end: Option<String>,
    limit: Option<i64>,
}

async fn list_events(
    State(state): State<AwState>,
    Path(id): Path<String>,
    Query(q): Query<EventsQuery>,
) -> ApiResult {
    if state.db.aw_bucket(&id).map_err(db_err)?.is_none() {
        return Err(err(
            StatusCode::NOT_FOUND,
            format!("There's no bucket named {id}"),
        ));
    }
    let start = q.start.map(|s| parse_timestamp(&Value::String(s)));
    let end = q.end.map(|s| parse_timestamp(&Value::String(s)));
    if matches!(start, Some(None)) || matches!(end, Some(None)) {
        return Err(err(StatusCode::BAD_REQUEST, "invalid start or end"));
    }
    let events = state
        .db
        .aw_events(&id, start.flatten(), end.flatten(), q.limit.unwrap_or(-1))
        .map_err(db_err)?;
    Ok(Json(events.iter().map(event_json).collect::<Vec<_>>()).into_response())
}

async fn insert_events(
    State(state): State<AwState>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> ApiResult {
    let Some(bucket) = state.db.aw_bucket(&id).map_err(db_err)? else {
        return Err(err(
            StatusCode::NOT_FOUND,
            format!("There's no bucket named {id}"),
        ));
    };
    let web = is_web_bucket(&id, &bucket.bucket_type);
    let items = match body {
        Value::Array(items) => items,
        single => vec![single],
    };
    let mut stored = Vec::new();
    for item in &items {
        let mut event =
            event_from_json(item).ok_or_else(|| err(StatusCode::BAD_REQUEST, "invalid event"))?;
        if web {
            scrub(&state, &mut event);
        }
        event.id = Some(state.db.aw_insert_event(&id, &event, 0.0).map_err(db_err)?);
        stored.push(event_json(&event));
    }
    Ok(Json(stored).into_response())
}

#[derive(Deserialize)]
struct HeartbeatQuery {
    pulsetime: Option<f64>,
}

async fn heartbeat(
    State(state): State<AwState>,
    Path(id): Path<String>,
    Query(q): Query<HeartbeatQuery>,
    Json(body): Json<Value>,
) -> ApiResult {
    let mut event =
        event_from_json(&body).ok_or_else(|| err(StatusCode::BAD_REQUEST, "invalid heartbeat"))?;
    let bucket_type = match state.db.aw_bucket(&id).map_err(db_err)? {
        Some(b) => b.bucket_type,
        None => {
            // Be lenient with watchers that skip bucket creation.
            let t = guess_bucket_type(&event.data);
            state
                .db
                .aw_create_bucket(&id, t, "unknown", &state.hostname)
                .map_err(db_err)?;
            t.to_string()
        }
    };
    if is_web_bucket(&id, &bucket_type) {
        scrub(&state, &mut event);
    }
    let pulsetime = q.pulsetime.unwrap_or(0.0).max(0.0);
    let merged = state
        .db
        .aw_heartbeat(&id, &event, pulsetime)
        .map_err(db_err)?;
    if is_web_bucket(&id, &bucket_type) {
        if let (Some(recorder), Some(tab)) = (
            &state.recorder,
            WebTab::from_heartbeat(&event.data, crate::time::now_ms()),
        ) {
            recorder.report_web_tab(tab);
        }
    }
    Ok(Json(event_json(&merged)).into_response())
}

fn host_is_loopback(host: &str) -> bool {
    let name = if let Some(rest) = host.strip_prefix('[') {
        rest.split(']').next().unwrap_or("")
    } else {
        host.rsplit_once(':').map(|(h, _)| h).unwrap_or(host)
    };
    matches!(
        name.to_ascii_lowercase().as_str(),
        "127.0.0.1" | "localhost" | "::1"
    )
}

async fn loopback_host_only(request: Request, next: Next) -> Response {
    let allowed = match request.headers().get(header::HOST) {
        Some(value) => value.to_str().map(host_is_loopback).unwrap_or(false),
        None => true,
    };
    if allowed {
        next.run(request).await
    } else {
        (StatusCode::FORBIDDEN, "forbidden host").into_response()
    }
}

fn origin_allowed(origin: &HeaderValue) -> bool {
    let Ok(origin) = origin.to_str() else {
        return false;
    };
    origin.starts_with("chrome-extension://")
        || origin.starts_with("moz-extension://")
        || origin.starts_with("safari-web-extension://")
        || origin.starts_with("http://127.0.0.1")
        || origin.starts_with("http://localhost")
}

pub fn router(state: AwState) -> Router {
    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::predicate(|origin, _| origin_allowed(origin)))
        .allow_methods([Method::GET, Method::POST, Method::DELETE, Method::OPTIONS])
        .allow_headers([header::CONTENT_TYPE]);
    Router::new()
        .route("/health", get(health))
        .route("/api/0/info", get(info))
        .route("/api/0/buckets", get(list_buckets))
        .route("/api/0/buckets/", get(list_buckets))
        .route(
            "/api/0/buckets/:id",
            get(get_bucket).post(create_bucket).delete(delete_bucket),
        )
        .route(
            "/api/0/buckets/:id/",
            get(get_bucket).post(create_bucket).delete(delete_bucket),
        )
        .route(
            "/api/0/buckets/:id/events",
            get(list_events).post(insert_events),
        )
        .route(
            "/api/0/buckets/:id/events/",
            get(list_events).post(insert_events),
        )
        .route(
            "/api/0/buckets/:id/heartbeat",
            axum::routing::post(heartbeat),
        )
        .route(
            "/api/0/buckets/:id/heartbeat/",
            axum::routing::post(heartbeat),
        )
        .layer(middleware::from_fn(loopback_host_only))
        .layer(cors)
        .with_state(state)
}

/// Bind `127.0.0.1:port` without address reuse, so a port held by another
/// program (for example ActivityWatch itself) is reported as busy instead
/// of being shared.
pub fn bind(port: u16) -> std::io::Result<std::net::TcpListener> {
    let listener = std::net::TcpListener::bind(("127.0.0.1", port))?;
    listener.set_nonblocking(true)?;
    Ok(listener)
}

/// Serve until the runtime stops.
pub async fn serve(listener: std::net::TcpListener, state: AwState) -> std::io::Result<()> {
    let listener = tokio::net::TcpListener::from_std(listener)?;
    axum::serve(listener, router(state)).await
}

/// Serve until `stop` fires (or its sender is dropped); the port is free
/// again when this returns. Used to move the API to another port live.
pub async fn serve_until(
    listener: std::net::TcpListener,
    state: AwState,
    stop: tokio::sync::oneshot::Receiver<()>,
) -> std::io::Result<()> {
    let listener = tokio::net::TcpListener::from_std(listener)?;
    axum::serve(listener, router(state))
        .with_graceful_shutdown(async move {
            let _ = stop.await;
        })
        .await
}

/// The port cannot be used because something else holds it (or the system
/// reserved it), as opposed to any other failure. Decided from the error
/// kind, never from the (localized) message.
pub fn port_unavailable(err: &std::io::Error) -> bool {
    matches!(
        err.kind(),
        std::io::ErrorKind::AddrInUse | std::io::ErrorKind::PermissionDenied
    )
}

/// The port the official aw-watcher-web extension always sends to: store
/// builds use `http://127.0.0.1:5600` and have no setting for it.
pub const EXTENSION_PORT: u16 = 5600;

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request as HttpRequest;
    use tower::ServiceExt;

    fn state() -> AwState {
        AwState {
            db: Arc::new(Database::open_in_memory().unwrap()),
            recorder: None,
            hostname: "test-host".into(),
        }
    }

    async fn call(
        app: &Router,
        method: &str,
        uri: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut req = HttpRequest::builder()
            .method(method)
            .uri(uri)
            .header(header::HOST, "127.0.0.1:5600");
        let body = match body {
            Some(v) => {
                req = req.header(header::CONTENT_TYPE, "application/json");
                Body::from(v.to_string())
            }
            None => Body::empty(),
        };
        let resp = app.clone().oneshot(req.body(body).unwrap()).await.unwrap();
        let status = resp.status();
        let bytes = axum::body::to_bytes(resp.into_body(), 1 << 20)
            .await
            .unwrap();
        let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (status, value)
    }

    #[tokio::test]
    async fn health_and_info() {
        let app = router(state());
        let (s, v) = call(&app, "GET", "/health", None).await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!(v["status"], "ok");
        let (s, v) = call(&app, "GET", "/api/0/info", None).await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!(v["hostname"], "test-host");
    }

    #[tokio::test]
    async fn bucket_lifecycle() {
        let app = router(state());
        let body =
            json!({"client": "aw-watcher-web-chrome", "type": "web.tab.current", "hostname": "h"});
        let (s, _) = call(
            &app,
            "POST",
            "/api/0/buckets/aw-watcher-web-chrome",
            Some(body.clone()),
        )
        .await;
        assert_eq!(s, StatusCode::OK);
        let (s, _) = call(
            &app,
            "POST",
            "/api/0/buckets/aw-watcher-web-chrome",
            Some(body),
        )
        .await;
        assert_eq!(s, StatusCode::NOT_MODIFIED);
        let (s, v) = call(&app, "GET", "/api/0/buckets/", None).await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!(v["aw-watcher-web-chrome"]["type"], "web.tab.current");
        let (s, _) = call(&app, "DELETE", "/api/0/buckets/aw-watcher-web-chrome", None).await;
        assert_eq!(s, StatusCode::OK);
        let (s, _) = call(&app, "GET", "/api/0/buckets/aw-watcher-web-chrome", None).await;
        assert_eq!(s, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn browser_events_follow_the_privacy_switches() {
        let db = Arc::new(Database::open_in_memory().unwrap());
        let privacy = crate::config::PrivacyConfig {
            record_window_titles: false,
            record_urls: false,
            ..Default::default()
        };
        let recorder = Recorder::new(db.clone(), Default::default(), &privacy);
        let app = router(AwState {
            db,
            recorder: Some(recorder),
            hostname: "test-host".into(),
        });
        let data = json!({"url": "https://example.org/private/path?x=1", "title": "Private", "incognito": false});
        let (s, _) = call(
            &app,
            "POST",
            "/api/0/buckets/aw-watcher-web-firefox/heartbeat?pulsetime=30",
            Some(json!({"timestamp": "2026-01-01T10:00:00Z", "duration": 0, "data": data})),
        )
        .await;
        assert_eq!(s, StatusCode::OK);
        let (_, v) = call(
            &app,
            "GET",
            "/api/0/buckets/aw-watcher-web-firefox/events",
            None,
        )
        .await;
        assert_eq!(v[0]["data"]["url"], "https://example.org/");
        assert!(v[0]["data"].get("title").is_none());
    }

    #[tokio::test]
    async fn heartbeats_merge_over_http() {
        let app = router(state());
        call(
            &app,
            "POST",
            "/api/0/buckets/w",
            Some(json!({"type": "web.tab.current", "client": "c", "hostname": "h"})),
        )
        .await;
        let data = json!({"url": "https://github.com/", "title": "GitHub", "audible": false, "incognito": false});
        for ts in [
            "2026-01-01T10:00:00Z",
            "2026-01-01T10:00:20Z",
            "2026-01-01T10:00:40Z",
        ] {
            let (s, _) = call(
                &app,
                "POST",
                "/api/0/buckets/w/heartbeat?pulsetime=30",
                Some(json!({"timestamp": ts, "duration": 0, "data": data})),
            )
            .await;
            assert_eq!(s, StatusCode::OK);
        }
        let (s, v) = call(&app, "GET", "/api/0/buckets/w/events?limit=10", None).await;
        assert_eq!(s, StatusCode::OK);
        let events = v.as_array().unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0]["duration"], 40.0);
    }

    #[tokio::test]
    async fn events_insert_and_time_filter() {
        let app = router(state());
        call(
            &app,
            "POST",
            "/api/0/buckets/b",
            Some(json!({"type": "t", "client": "c", "hostname": "h"})),
        )
        .await;
        let batch = json!([
            {"timestamp": "2026-01-01T09:00:00Z", "duration": 60, "data": {"a": 1}},
            {"timestamp": "2026-01-01T12:00:00+00:00", "duration": 60, "data": {"a": 2}}
        ]);
        let (s, v) = call(&app, "POST", "/api/0/buckets/b/events", Some(batch)).await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!(v.as_array().unwrap().len(), 2);
        let (_, v) = call(
            &app,
            "GET",
            "/api/0/buckets/b/events?start=2026-01-01T11:00:00Z&end=2026-01-01T13:00:00Z",
            None,
        )
        .await;
        let events = v.as_array().unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0]["data"]["a"], 2);
        let (s, _) = call(&app, "GET", "/api/0/buckets/missing/events", None).await;
        assert_eq!(s, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn heartbeat_to_unknown_bucket_creates_it() {
        let st = state();
        let app = router(st.clone());
        let (s, _) = call(
            &app,
            "POST",
            "/api/0/buckets/aw-watcher-web-firefox/heartbeat?pulsetime=60",
            Some(json!({"timestamp": 1_767_261_600.0, "duration": 0, "data": {"url": "https://docs.rs/"}})),
        )
        .await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!(
            st.db
                .aw_bucket("aw-watcher-web-firefox")
                .unwrap()
                .unwrap()
                .bucket_type,
            "web.tab.current"
        );
    }

    #[tokio::test]
    async fn foreign_host_header_is_refused() {
        let app = router(state());
        let req = HttpRequest::builder()
            .uri("/api/0/info")
            .header(header::HOST, "evil.example:5600")
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::FORBIDDEN);
    }

    #[test]
    fn host_and_origin_rules() {
        assert!(host_is_loopback("127.0.0.1:5600"));
        assert!(host_is_loopback("localhost"));
        assert!(host_is_loopback("[::1]:5600"));
        assert!(!host_is_loopback("example.com:5600"));
        assert!(origin_allowed(&HeaderValue::from_static(
            "chrome-extension://abc"
        )));
        assert!(origin_allowed(&HeaderValue::from_static(
            "moz-extension://abc"
        )));
        assert!(!origin_allowed(&HeaderValue::from_static(
            "https://example.com"
        )));
    }

    #[test]
    fn timestamp_formats() {
        let expected = 1_767_261_600_000;
        assert_eq!(
            parse_timestamp(&json!("2026-01-01T10:00:00Z")),
            Some(expected)
        );
        assert_eq!(
            parse_timestamp(&json!("2026-01-01T10:00:00.000000+00:00")),
            Some(expected)
        );
        assert_eq!(
            parse_timestamp(&json!("2026-01-01T10:00:00")),
            Some(expected)
        );
        assert_eq!(parse_timestamp(&json!(1_767_261_600)), Some(expected));
        assert_eq!(
            parse_timestamp(&json!(1_767_261_600_000i64)),
            Some(expected)
        );
        assert_eq!(parse_timestamp(&json!("garbage")), None);
    }

    #[test]
    fn busy_port_is_reported_not_shared() {
        let first = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = first.local_addr().unwrap().port();
        assert!(bind(port).is_err());
    }
}
