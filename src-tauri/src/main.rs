#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

//! LogAgent Community: tray application, recorder and AW-compatible server.

mod breaks_app;
mod data_commands;
mod progress_toast;
mod settings_commands;

use logagent_community::aw_server::{self, AwState};
use logagent_community::config::Config;
use logagent_community::db::usage::BasicUsage;
use logagent_community::db::Database;
use logagent_community::i18n::{self, Lang, Text};
use logagent_community::paths::AppPaths;
use logagent_community::recorder::{Recorder, RecorderStatus};
use logagent_community::{autostart, logging, single_instance, PRODUCT_NAME};
use serde::Serialize;
use std::sync::{Arc, Mutex};
use tauri::{
    AppHandle, CustomMenuItem, Manager, RunEvent, State, SystemTray, SystemTrayEvent,
    SystemTrayMenu, SystemTrayMenuItem, WindowEvent,
};

const TRAY_ID: &str = "org.logagent.community.tray";
const MENU_TOGGLE: &str = "toggle_tracking";
const MENU_OPEN: &str = "open";
const MENU_AUTOSTART: &str = "autostart";
const MENU_QUIT: &str = "quit";

#[derive(Debug, Clone, Default, Serialize)]
struct AwServerStatus {
    enabled: bool,
    port: u16,
    listening: bool,
    error: Option<String>,
    /// The port is held by another program (or reserved by the system).
    port_busy: bool,
    /// The port the official browser extension sends to.
    extension_port: u16,
}

struct AppState {
    paths: AppPaths,
    db: Arc<Database>,
    recorder: Recorder,
    config: Mutex<Config>,
    aw: Mutex<AwServerStatus>,
    /// Stops the running ActivityWatch API server.
    aw_stop: Mutex<Option<tokio::sync::oneshot::Sender<()>>>,
}

#[derive(Serialize)]
struct StatusDto {
    recorder: RecorderStatus,
    activitywatch: AwServerStatus,
    autostart: bool,
    data_dir: String,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl AppState {
    fn save_config(&self, cfg: &Config) {
        if let Err(err) = cfg.save(&self.paths.config_file()) {
            log::error!("config: cannot save: {err}");
        }
    }
}

#[tauri::command]
fn get_basic_usage(
    state: State<'_, Arc<AppState>>,
    start: i64,
    end: i64,
) -> Result<BasicUsage, String> {
    // Includes the segment the recorder has not written yet.
    let live = state.recorder.live();
    state
        .db
        .get_basic_usage_live(Some(&live), start, end)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_status(state: State<'_, Arc<AppState>>) -> StatusDto {
    StatusDto {
        recorder: state.recorder.status(),
        activitywatch: lock(&state.aw).clone(),
        autostart: autostart::is_enabled(),
        data_dir: state.paths.base.display().to_string(),
    }
}

#[tauri::command]
fn get_config(state: State<'_, Arc<AppState>>) -> Config {
    lock(&state.config).clone()
}

#[tauri::command]
fn set_tracking(app: AppHandle, state: State<'_, Arc<AppState>>, enabled: bool) {
    apply_tracking(&app, &state, enabled);
}

#[tauri::command]
fn set_autostart(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    enabled: bool,
) -> Result<(), String> {
    apply_autostart(&app, &state, enabled)
}

fn tray_set_title(app: &AppHandle, id: &str, title: &str) {
    if let Some(tray) = app.tray_handle_by_id(TRAY_ID) {
        let _ = tray.get_item(id).set_title(title);
    }
}

fn tray_set_selected(app: &AppHandle, id: &str, selected: bool) {
    if let Some(tray) = app.tray_handle_by_id(TRAY_ID) {
        let _ = tray.get_item(id).set_selected(selected);
    }
}

fn tray_set_tooltip(app: &AppHandle, lang: Lang, paused: bool) {
    if let Some(tray) = app.tray_handle_by_id(TRAY_ID) {
        let _ = tray.set_tooltip(&i18n::tooltip(lang, paused));
    }
}

/// Retitle every tray item in the current language (after a language
/// change; no restart needed).
pub(crate) fn retitle_tray(app: &AppHandle, state: &AppState) {
    let (lang, enabled) = {
        let cfg = lock(&state.config);
        (cfg.lang(), cfg.tracking.enabled)
    };
    tray_set_title(app, MENU_OPEN, &i18n::text(lang, Text::Open));
    tray_set_title(app, MENU_TOGGLE, &i18n::toggle_text(lang, enabled));
    tray_set_title(
        app,
        MENU_AUTOSTART,
        &i18n::text(lang, Text::StartWithSystem),
    );
    tray_set_title(app, MENU_QUIT, &i18n::text(lang, Text::Quit));
    tray_set_tooltip(app, lang, !enabled);
    breaks_app::retitle_tray(app, lang);
    log::info!(
        "tray: menu in {lang:?}: {} | {} | {}",
        i18n::text(lang, Text::Open),
        i18n::toggle_text(lang, enabled),
        i18n::text(lang, Text::Quit)
    );
}

fn apply_tracking(app: &AppHandle, state: &AppState, enabled: bool) {
    state.recorder.set_paused(!enabled);
    let mut cfg = lock(&state.config);
    cfg.tracking.enabled = enabled;
    state.save_config(&cfg);
    let lang = cfg.lang();
    drop(cfg);
    tray_set_title(app, MENU_TOGGLE, &i18n::toggle_text(lang, enabled));
    tray_set_tooltip(app, lang, !enabled);
    log::info!("tracking {}", if enabled { "resumed" } else { "paused" });
}

fn apply_autostart(app: &AppHandle, state: &AppState, enabled: bool) -> Result<(), String> {
    autostart::set_enabled(enabled).map_err(|e| e.to_string())?;
    let mut cfg = lock(&state.config);
    cfg.autostart = enabled;
    state.save_config(&cfg);
    tray_set_selected(app, MENU_AUTOSTART, enabled);
    Ok(())
}

fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn quit(app: &AppHandle) {
    breaks_app::shutdown(app);
    if let Some(state) = app.try_state::<Arc<AppState>>() {
        state.recorder.shutdown();
    }
    app.exit(0);
}

fn build_tray(cfg: &Config) -> SystemTray {
    let lang = cfg.lang();
    let mut autostart_item =
        CustomMenuItem::new(MENU_AUTOSTART, i18n::text(lang, Text::StartWithSystem));
    autostart_item.selected = cfg.autostart;
    let menu = SystemTrayMenu::new()
        .add_item(CustomMenuItem::new(MENU_OPEN, i18n::text(lang, Text::Open)))
        .add_item(CustomMenuItem::new(
            MENU_TOGGLE,
            i18n::toggle_text(lang, cfg.tracking.enabled),
        ))
        .add_item(autostart_item)
        .add_native_item(SystemTrayMenuItem::Separator);
    let [break_now, dnd] = breaks_app::tray_items(
        cfg.breaks.dnd.is_active(logagent_community::time::now_ms()),
        lang,
    );
    let menu = menu
        .add_item(break_now)
        .add_item(dnd)
        .add_native_item(SystemTrayMenuItem::Separator)
        .add_item(CustomMenuItem::new(MENU_QUIT, i18n::text(lang, Text::Quit)));
    SystemTray::new()
        .with_id(TRAY_ID)
        .with_menu(menu)
        .with_tooltip(&i18n::tooltip(lang, !cfg.tracking.enabled))
}

fn on_tray_event(app: &AppHandle, event: SystemTrayEvent) {
    match event {
        SystemTrayEvent::LeftClick { .. } | SystemTrayEvent::DoubleClick { .. } => show_main(app),
        SystemTrayEvent::MenuItemClick { id, .. } => {
            let state = app.state::<Arc<AppState>>().inner().clone();
            match id.as_str() {
                MENU_OPEN => show_main(app),
                MENU_TOGGLE => apply_tracking(app, &state, state.recorder.is_paused()),
                MENU_AUTOSTART => {
                    let enable = !autostart::is_enabled();
                    if let Err(err) = apply_autostart(app, &state, enable) {
                        log::error!("autostart: {err}");
                    }
                }
                MENU_QUIT => quit(app),
                other => {
                    breaks_app::on_tray_item(app, other);
                }
            }
        }
        _ => {}
    }
}

fn start_aw_server(state: &Arc<AppState>) {
    let cfg = lock(&state.config).activitywatch.clone();
    let mut status = AwServerStatus {
        enabled: cfg.enabled,
        port: cfg.port,
        extension_port: aw_server::EXTENSION_PORT,
        ..AwServerStatus::default()
    };
    if !cfg.enabled {
        *lock(&state.aw) = status;
        return;
    }
    match aw_server::bind(cfg.port) {
        Ok(listener) => {
            serve_aw(state, listener, cfg.port);
            return;
        }
        Err(err) => {
            // Another program (ActivityWatch, or another tracker) holds the
            // port. Keep recording; only the browser extension link is off.
            log::warn!(
                "aw: port {} is busy ({err}); the ActivityWatch API is disabled. Change activitywatch.port in config.json to use another port.",
                cfg.port
            );
            status.port_busy = aw_server::port_unavailable(&err);
            status.error = Some(err.to_string());
        }
    }
    *lock(&state.aw) = status;
}

/// Serve the API on an already bound listener, stopping the previous
/// server first.
fn serve_aw(state: &Arc<AppState>, listener: std::net::TcpListener, port: u16) {
    if let Some(old) = lock(&state.aw_stop).take() {
        let _ = old.send(());
    }
    let (stop, stopped) = tokio::sync::oneshot::channel();
    *lock(&state.aw_stop) = Some(stop);
    *lock(&state.aw) = AwServerStatus {
        enabled: true,
        port,
        listening: true,
        error: None,
        port_busy: false,
        extension_port: aw_server::EXTENSION_PORT,
    };
    log::info!("aw: listening on 127.0.0.1:{port}");
    let aw_state = AwState {
        db: state.db.clone(),
        recorder: Some(state.recorder.clone()),
        hostname: hostname(),
    };
    let shared = state.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(err) = aw_server::serve_until(listener, aw_state, stopped).await {
            log::error!("aw: server stopped: {err}");
            let mut s = lock(&shared.aw);
            if s.port == port {
                s.listening = false;
                s.error = Some(err.to_string());
            }
        }
    });
}

/// Move the ActivityWatch API to `port` (or retry the current one), live.
/// The new port is bound first; on failure nothing changes and the error
/// is returned. On success the old server stops and the port is saved.
#[tauri::command]
fn set_activitywatch_port(
    state: State<'_, Arc<AppState>>,
    port: u16,
) -> Result<AwServerStatus, String> {
    let port = logagent_community::settings::check_activitywatch_port(port)?;
    let state = state.inner().clone();
    {
        let s = lock(&state.aw);
        if s.listening && s.port == port {
            return Ok(s.clone());
        }
    }
    match aw_server::bind(port) {
        Ok(listener) => {
            serve_aw(&state, listener, port);
            let unchanged = {
                let cfg = lock(&state.config);
                cfg.activitywatch.port == port && cfg.activitywatch.enabled
            };
            if !unchanged {
                // The server already listens; a failed save is reported but
                // the port is kept for this run.
                if let Err(err) = settings_commands::save_activitywatch_port(&state, port) {
                    log::error!("aw: {err}");
                }
            }
            Ok(lock(&state.aw).clone())
        }
        Err(err) => {
            log::warn!("aw: cannot use port {port}: {err}");
            let busy = aw_server::port_unavailable(&err);
            let mut s = lock(&state.aw);
            if !s.listening && s.port == port {
                s.port_busy = busy;
                s.error = Some(err.to_string());
            }
            Err(if busy {
                format!("port {port} is used by another program")
            } else {
                err.to_string()
            })
        }
    }
}

fn hostname() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "localhost".to_string())
}

fn main() {
    let paths = AppPaths::resolve();
    if let Err(err) = paths.ensure() {
        eprintln!("cannot create {}: {err}", paths.base.display());
        std::process::exit(1);
    }
    logging::init(&paths.log_dir());

    let _instance = match single_instance::acquire(&paths.lock_file()) {
        Ok(Some(guard)) => guard,
        Ok(None) => {
            log::info!("another instance is running; exiting");
            return;
        }
        Err(err) => {
            log::error!("single instance check failed: {err}");
            std::process::exit(1);
        }
    };

    let config = Config::load(&paths.config_file());
    let db = match Database::open(&paths.database_file()) {
        Ok(db) => Arc::new(db),
        Err(err) => {
            log::error!("cannot open database: {err}");
            std::process::exit(1);
        }
    };
    log::info!(
        "{PRODUCT_NAME} {} starting; data in {}",
        env!("CARGO_PKG_VERSION"),
        paths.base.display()
    );

    let recorder = Recorder::new(db.clone(), config.tracking.clone(), &config.privacy);
    let start_hidden =
        std::env::args().any(|a| a == autostart::MINIMIZED_FLAG) && config.start_minimized;
    let tray = build_tray(&config);
    let state = Arc::new(AppState {
        paths,
        db,
        recorder,
        config: Mutex::new(config),
        aw: Mutex::new(AwServerStatus::default()),
        aw_stop: Mutex::new(None),
    });

    let app = tauri::Builder::default()
        .system_tray(tray)
        .on_system_tray_event(on_tray_event)
        .manage(state.clone())
        .manage(Arc::new(progress_toast::Toasts::default()))
        .invoke_handler(tauri::generate_handler![
            get_basic_usage,
            get_status,
            get_config,
            set_tracking,
            set_autostart,
            set_activitywatch_port,
            settings_commands::set_break_fullscreen,
            data_commands::list_categories,
            data_commands::create_category,
            data_commands::update_category,
            data_commands::delete_category,
            data_commands::list_category_rules,
            data_commands::create_category_rule,
            data_commands::update_category_rule,
            data_commands::delete_category_rule,
            data_commands::list_uncategorized,
            data_commands::assign_category,
            data_commands::get_timeline,
            data_commands::list_planned_blocks,
            data_commands::create_planned_block,
            data_commands::update_planned_block,
            data_commands::delete_planned_block,
            data_commands::get_calendar_items,
            data_commands::import_ics,
            data_commands::list_ics_sources,
            data_commands::delete_ics_source,
            data_commands::get_day_review,
            data_commands::close_day,
            data_commands::get_day_note,
            data_commands::get_widget_state,
            data_commands::get_usage_series,
            data_commands::get_focus_metrics,
            data_commands::get_metrics_series,
            breaks_app::get_break_state,
            breaks_app::postpone_break,
            breaks_app::skip_break,
            breaks_app::finish_break,
            breaks_app::start_break_now,
            breaks_app::set_dnd,
            breaks_app::get_break_history,
            breaks_app::get_break_stats,
            breaks_app::get_profile,
            breaks_app::get_achievements,
            breaks_app::get_xp_history,
            settings_commands::update_break_settings,
            settings_commands::set_gamification_enabled,
            settings_commands::update_privacy_settings,
            settings_commands::set_afk_threshold,
            settings_commands::set_language,
            settings_commands::set_onboarding_completed,
            settings_commands::set_progress_toasts,
            progress_toast::get_progress_toast,
            progress_toast::open_achievements,
            progress_toast::dismiss_progress_toast,
            progress_toast::preview_progress_toast
        ])
        .setup(move |app| {
            let state = app.state::<Arc<AppState>>().inner().clone();
            state.recorder.start();
            start_aw_server(&state);
            breaks_app::start(&app.handle(), state.clone());
            if !start_hidden {
                show_main(&app.handle());
            }
            Ok(())
        })
        .on_window_event(|event| {
            if let WindowEvent::CloseRequested { api, .. } = event.event() {
                if event.window().label() == "main" {
                    // Closing the window keeps the app running in the tray.
                    api.prevent_close();
                    let _ = event.window().hide();
                } else if event.window().label() == "break" {
                    breaks_app::on_break_window_closed(&event.window().app_handle());
                } else if progress_toast::is_popup(event.window().label()) {
                    api.prevent_close();
                    progress_toast::on_popup_closed(&event.window().app_handle());
                } else if breaks_app::is_fullscreen_window(event.window().label()) {
                    // Alt+F4 on the full-screen break: finish early, like Esc.
                    // The window is hidden, never destroyed.
                    api.prevent_close();
                    breaks_app::on_break_window_closed(&event.window().app_handle());
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("failed to build the application");

    app.run(|handle, event| match event {
        RunEvent::ExitRequested { api, .. } => {
            // Keep running in the tray when the last window is gone.
            api.prevent_exit();
        }
        RunEvent::Exit => {
            breaks_app::save_counters(handle);
            if let Some(state) = handle.try_state::<Arc<AppState>>() {
                state.recorder.shutdown();
            }
        }
        _ => {}
    });
}
