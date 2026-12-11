//! Tauri wiring for timer breaks and gamification: a one-second tick
//! thread, the break window, commands, events and two tray items. All
//! decisions are made by `breaks::scheduler` and `gamification::engine`.

use crate::{lock, AppState};
use logagent_community::breaks::config::{BreaksConfig, DndConfig, FullscreenConfig};
use logagent_community::breaks::scheduler::{Effect, Input, Scheduler, Snapshot};
use logagent_community::breaks::store::{BreakStats, HistoryRow};
use logagent_community::breaks::{sounds, BreakKind, Outcome};
use logagent_community::gamification::engine::{self, AchievementView, Profile};
use logagent_community::gamification::store::XpEntry;
use logagent_community::i18n::{self, Lang, Text};
use logagent_community::recorder::platform;
use logagent_community::time::now_ms;
use serde::Serialize;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{
    AppHandle, CustomMenuItem, Manager, PhysicalPosition, PhysicalSize, State, Window,
    WindowBuilder, WindowUrl,
};

pub const MENU_BREAK_NOW: &str = "break_now";
pub const MENU_DND: &str = "dnd";
const BREAK_WINDOW: &str = "break";
/// Full-screen break on the primary monitor; other monitors get
/// `break-full-1`, `break-full-2`, ...
const FULL_WINDOW: &str = "break-full";
const GAMIFICATION_EVERY_TICKS: u32 = 60;
/// The break counters are saved this often (and at quit).
const SAVE_COUNTERS_EVERY_TICKS: u32 = 30;

pub struct BreaksRuntime {
    app_state: Arc<AppState>,
    scheduler: Mutex<Scheduler>,
    /// Level after the last refresh; `None` until the first one.
    level: Mutex<Option<u32>>,
    /// `starts_at` of a warning whose window the user closed.
    dismissed_warning: Mutex<Option<i64>>,
}

#[derive(Serialize, Clone)]
pub struct BreakStateDto {
    #[serde(flatten)]
    snapshot: Snapshot,
    dnd: DndConfig,
    dnd_active: bool,
    sounds: bool,
    /// The interface language, resolved (en or ru), for the break window.
    language: Lang,
    /// Which kinds run full screen (`breaks.fullscreen`).
    fullscreen: FullscreenConfig,
}

#[derive(Serialize, Clone)]
struct WarningEvent {
    kind: BreakKind,
    starts_at: i64,
    starts_in_secs: i64,
    sound: Option<&'static str>,
}

#[derive(Serialize, Clone)]
struct StartedEvent {
    kind: BreakKind,
    started_at: i64,
    ends_at: i64,
    duration_secs: i64,
    sound: Option<&'static str>,
}

#[derive(Serialize, Clone)]
struct EndedEvent {
    kind: BreakKind,
    outcome: Outcome,
    /// Row in the history; `None` for a postponement (not over yet).
    history_id: Option<i64>,
    resume_at: Option<i64>,
    postpone_count: u32,
    sound: Option<&'static str>,
}

#[derive(Serialize, Clone)]
struct LevelUpEvent {
    level: u32,
    previous_level: u32,
    xp: i64,
    sound: Option<&'static str>,
}

#[derive(Serialize, Clone)]
struct AchievementEvent {
    id: &'static str,
    title: &'static str,
    description: &'static str,
    xp: i64,
    sound: Option<&'static str>,
}

fn breaks_cfg(rt: &BreaksRuntime) -> BreaksConfig {
    lock(&rt.app_state.config).breaks.clone()
}

fn sound(rt: &BreaksRuntime, key: &'static str) -> Option<&'static str> {
    breaks_cfg(rt).sounds.then_some(key)
}

fn state_dto(rt: &BreaksRuntime) -> BreakStateDto {
    let now = now_ms();
    let lang = lock(&rt.app_state.config).lang();
    let cfg = breaks_cfg(rt);
    BreakStateDto {
        language: lang,
        snapshot: lock(&rt.scheduler).snapshot(now),
        dnd_active: cfg.dnd.is_active(now),
        dnd: cfg.dnd,
        sounds: cfg.sounds,
        fullscreen: cfg.fullscreen,
    }
}

/// Create the runtime, register it and start the tick thread.
pub fn start(app: &AppHandle, app_state: Arc<AppState>) {
    let (cfg, afk_secs) = {
        let c = lock(&app_state.config);
        (c.breaks.clone(), c.tracking.afk_threshold_secs)
    };
    let mut scheduler = Scheduler::new(cfg);
    // A restart within the away threshold continues the counters; a longer
    // one starts every interval again.
    if let Some(saved) = app_state.db.load_break_counters() {
        let kept = scheduler.restore_counters(&saved, now_ms(), afk_secs as i64 * 1000);
        log::info!(
            "breaks: counters {}",
            if kept { "restored" } else { "reset" }
        );
    }
    let rt = Arc::new(BreaksRuntime {
        app_state,
        scheduler: Mutex::new(scheduler),
        level: Mutex::new(None),
        dismissed_warning: Mutex::new(None),
    });
    app.manage(rt.clone());
    let app = app.clone();
    std::thread::Builder::new()
        .name("breaks".into())
        .spawn(move || {
            refresh_gamification(&app, &rt);
            let mut n = 0u32;
            loop {
                std::thread::sleep(Duration::from_secs(1));
                tick(&app, &rt);
                n += 1;
                if n % GAMIFICATION_EVERY_TICKS == 0 {
                    refresh_gamification(&app, &rt);
                }
                if n % SAVE_COUNTERS_EVERY_TICKS == 0 {
                    save_counters_of(&rt);
                }
            }
        })
        .expect("spawn breaks thread");
}

fn tick(app: &AppHandle, rt: &BreaksRuntime) {
    let now = now_ms();
    let state = &rt.app_state;
    let mut dnd = {
        let mut cfg = lock(&state.config);
        if cfg.breaks.dnd.is_expired(now) {
            cfg.breaks.dnd = DndConfig::default();
            state.save_config(&cfg);
            set_dnd_check(app, false);
        }
        cfg.breaks.dnd.is_active(now)
    };
    let cfg = breaks_cfg(rt);
    dnd &= cfg.enabled;
    let status = state.recorder.status();
    let input = Input {
        now_ms: now,
        idle_ms: platform::idle_ms().unwrap_or(0),
        away: status.away,
        paused: state.recorder.is_paused(),
        fullscreen: status.fullscreen,
        dnd,
    };
    let fx = {
        let mut s = lock(&rt.scheduler);
        let mut fx = Vec::new();
        if *s.config() != cfg {
            fx = s.set_config(cfg, now);
        }
        fx.extend(s.tick(input));
        fx
    };
    handle_effects(app, rt, fx);
    let _ = app.emit_all("break-state", state_dto(rt));
}

fn handle_effects(app: &AppHandle, rt: &BreaksRuntime, fx: Vec<Effect>) {
    if fx.is_empty() {
        return;
    }
    let mut ended = false;
    for e in fx {
        match e {
            Effect::Warning { kind, starts_at } => {
                let _ = app.emit_all(
                    "break-warning",
                    WarningEvent {
                        kind,
                        starts_at,
                        starts_in_secs: ((starts_at - now_ms()).max(0) + 999) / 1000,
                        sound: sound(rt, sounds::BREAK_WARNING),
                    },
                );
            }
            Effect::Started {
                kind,
                started_at,
                ends_at,
            } => {
                let _ = app.emit_all(
                    "break-started",
                    StartedEvent {
                        kind,
                        started_at,
                        ends_at,
                        duration_secs: (ends_at - started_at) / 1000,
                        sound: sound(rt, sounds::BREAK_START),
                    },
                );
            }
            Effect::Postponed {
                kind,
                resume_at,
                postpone_count,
            } => {
                let _ = app.emit_all(
                    "break-ended",
                    EndedEvent {
                        kind,
                        outcome: Outcome::Postponed,
                        history_id: None,
                        resume_at: Some(resume_at),
                        postpone_count,
                        sound: None,
                    },
                );
            }
            Effect::Ended(record) => {
                let id = match rt.app_state.db.insert_break(&record) {
                    Ok(id) => Some(id),
                    Err(err) => {
                        log::error!("breaks: cannot store the outcome: {err}");
                        None
                    }
                };
                log::info!(
                    "breaks: {} break {}",
                    record.kind.as_str(),
                    record.outcome.as_str()
                );
                let _ = app.emit_all(
                    "break-ended",
                    EndedEvent {
                        kind: record.kind,
                        outcome: record.outcome,
                        history_id: id,
                        resume_at: None,
                        postpone_count: record.postpone_count,
                        sound: if record.outcome == Outcome::Completed {
                            sound(rt, sounds::BREAK_END)
                        } else {
                            None
                        },
                    },
                );
                ended = true;
            }
        }
    }
    update_break_window(app, rt);
    if ended {
        refresh_gamification(app, rt);
    }
}

/// What the break windows should show.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Show {
    Nothing,
    /// The small window, not focused.
    Warning,
    /// The small window, focused.
    Break,
    /// Every monitor covered, the primary one focused.
    FullBreak,
}

pub fn is_fullscreen_window(label: &str) -> bool {
    label == FULL_WINDOW || label.starts_with("break-full-")
}

/// Show the break window for a running break (focused, full screen when
/// `breaks.fullscreen` says so) or a warning (small, not focused); hide it
/// otherwise. Windows are only hidden, never closed: closing the small
/// window means "finish early". Window calls run on their own thread: in
/// Tauri 1 creating a window from the main thread can deadlock on Windows.
fn update_break_window(app: &AppHandle, rt: &BreaksRuntime) {
    let snap = lock(&rt.scheduler).snapshot(now_ms());
    let dismissed = *lock(&rt.dismissed_warning);
    let title = i18n::text(lock(&rt.app_state.config).lang(), Text::BreakWindowTitle);
    let full = breaks_cfg(rt).fullscreen;
    let want = if let Some(cur) = &snap.current {
        if full.get(cur.kind) {
            Show::FullBreak
        } else {
            Show::Break
        }
    } else {
        match &snap.upcoming {
            Some(u) if u.warned && !u.deferred && dismissed != Some(u.starts_at) => Show::Warning,
            _ => Show::Nothing,
        }
    };
    let app = app.clone();
    std::thread::spawn(move || {
        if want != Show::FullBreak {
            hide_full_windows(&app);
        }
        match want {
            Show::Nothing => {
                if let Some(w) = app.get_window(BREAK_WINDOW) {
                    let _ = w.hide();
                }
            }
            Show::Warning | Show::Break => show_small(&app, &title, want == Show::Break),
            Show::FullBreak => {
                if let Some(w) = app.get_window(BREAK_WINDOW) {
                    let _ = w.hide();
                }
                show_full(&app, &title);
            }
        }
    });
}

fn show_small(app: &AppHandle, title: &str, focus: bool) {
    if let Some(w) = app.get_window(BREAK_WINDOW) {
        let _ = w.set_title(title);
        let _ = w.show();
        if focus {
            let _ = w.set_focus();
        }
        return;
    }
    let built = WindowBuilder::new(app, BREAK_WINDOW, WindowUrl::App("break.html".into()))
        .title(title)
        .inner_size(400.0, 260.0)
        .resizable(false)
        .always_on_top(true)
        .focused(focus)
        .center()
        .build();
    if let Err(err) = built {
        log::error!("breaks: cannot open the break window: {err}");
    }
}

fn hide_full_windows(app: &AppHandle) {
    for (label, w) in app.windows() {
        if is_fullscreen_window(&label) {
            let _ = w.hide();
        }
    }
}

/// Cover every monitor: a borderless, always-on-top window per monitor,
/// switched to full screen so it also covers the taskbar. Input is not
/// blocked; the buttons and Esc stay available.
fn show_full(app: &AppHandle, title: &str) {
    let Some(probe) = app.get_window("main") else {
        log::error!("breaks: no main window to list monitors");
        return;
    };
    let primary = probe.primary_monitor().ok().flatten();
    let mut monitors = probe.available_monitors().unwrap_or_default();
    // Primary first, so it gets the focused `break-full` window.
    if let Some(p) = &primary {
        monitors.sort_by_key(|m| (m.position() != p.position() || m.size() != p.size()) as u8);
    }
    if monitors.is_empty() {
        if let Some(p) = primary {
            monitors.push(p);
        }
    }
    let mut used = 0;
    for (i, m) in monitors.iter().enumerate() {
        let label = if i == 0 {
            FULL_WINDOW.to_string()
        } else {
            format!("{FULL_WINDOW}-{i}")
        };
        let w = match app.get_window(&label) {
            Some(w) => w,
            None => match WindowBuilder::new(app, &label, WindowUrl::App("break.html".into()))
                .title(title)
                .decorations(false)
                .always_on_top(true)
                .skip_taskbar(i > 0)
                .resizable(false)
                .visible(false)
                .build()
            {
                Ok(w) => w,
                Err(err) => {
                    log::error!("breaks: cannot open the full-screen break window: {err}");
                    continue;
                }
            },
        };
        let _ = w.set_title(title);
        cover(&w, m.position(), m.size(), i == 0);
        used = i + 1;
    }
    // Monitors that were unplugged since the last break.
    for (label, w) in app.windows() {
        if let Some(n) = label
            .strip_prefix("break-full-")
            .and_then(|n| n.parse::<usize>().ok())
        {
            if n >= used {
                let _ = w.hide();
            }
        }
    }
}

fn cover(w: &Window, pos: &PhysicalPosition<i32>, size: &PhysicalSize<u32>, focus: bool) {
    let _ = w.set_fullscreen(false);
    let _ = w.set_position(*pos);
    let _ = w.set_size(*size);
    let _ = w.set_fullscreen(true);
    let _ = w.set_always_on_top(true);
    let _ = w.show();
    if focus {
        let _ = w.set_focus();
    }
}

/// The user closed the break window: a running break ends early, a
/// warning is dismissed (the break still starts on time).
pub fn on_break_window_closed(app: &AppHandle) {
    let Some(rt) = app.try_state::<Arc<BreaksRuntime>>() else {
        return;
    };
    let rt = rt.inner().clone();
    let now = now_ms();
    let fx = {
        let mut s = lock(&rt.scheduler);
        if s.current_kind().is_some() {
            s.finish(now).unwrap_or_default()
        } else {
            *lock(&rt.dismissed_warning) = s.snapshot(now).upcoming.map(|u| u.starts_at);
            Vec::new()
        }
    };
    handle_effects(app, &rt, fx);
}

/// Record a running or postponed break before the app quits, and save the
/// counters.
pub fn shutdown(app: &AppHandle) {
    if let Some(rt) = app.try_state::<Arc<BreaksRuntime>>() {
        let fx = lock(&rt.scheduler).shutdown(now_ms());
        for e in fx {
            if let Effect::Ended(r) = e {
                let _ = rt.app_state.db.insert_break(&r);
            }
        }
        save_counters_of(&rt);
    }
}

/// Save the break counters (also called when the process exits).
pub fn save_counters(app: &AppHandle) {
    if let Some(rt) = app.try_state::<Arc<BreaksRuntime>>() {
        save_counters_of(&rt);
    }
}

fn save_counters_of(rt: &BreaksRuntime) {
    let counters = lock(&rt.scheduler).counters(now_ms());
    if let Err(err) = rt.app_state.db.save_break_counters(&counters) {
        log::warn!("breaks: cannot save the counters: {err}");
    }
}

/// The break settings were changed: apply them now, not on the next tick.
pub fn config_changed(app: &AppHandle) {
    let Some(rt) = app.try_state::<Arc<BreaksRuntime>>() else {
        return;
    };
    let rt = rt.inner().clone();
    let cfg = breaks_cfg(&rt);
    let fx = {
        let mut s = lock(&rt.scheduler);
        if *s.config() != cfg {
            s.set_config(cfg, now_ms())
        } else {
            Vec::new()
        }
    };
    handle_effects(app, &rt, fx);
    // Also retitles an open break window after a language change.
    update_break_window(app, &rt);
    let _ = app.emit_all("break-state", state_dto(&rt));
}

fn refresh_gamification(app: &AppHandle, rt: &BreaksRuntime) {
    let cfg = lock(&rt.app_state.config).gamification.clone();
    let r = match engine::refresh(&rt.app_state.db, &cfg, &chrono::Local, now_ms()) {
        Ok(r) => r,
        Err(err) => {
            log::error!("gamification: refresh failed: {err}");
            return;
        }
    };
    let level = r.profile.level.level;
    let previous = lock(&rt.level).replace(level);
    // The first refresh after start only takes stock (it may catch up on a
    // lot of history); events are for what happens while running.
    let Some(previous) = previous else {
        return;
    };
    if !cfg.enabled {
        return;
    }
    let snd = |key| breaks_cfg(rt).sounds.then_some(key);
    for def in &r.unlocked {
        let key = if def.id.starts_with("streak_") {
            sounds::STREAK
        } else {
            sounds::ACHIEVEMENT
        };
        crate::progress_toast::achievement(app, def);
        let _ = app.emit_all(
            "achievement-unlocked",
            AchievementEvent {
                id: def.id,
                title: def.title,
                description: def.description,
                xp: def.xp,
                sound: snd(key),
            },
        );
    }
    if level > previous {
        crate::progress_toast::level_up(app, level, r.profile.level.xp);
        let _ = app.emit_all(
            "level-up",
            LevelUpEvent {
                level,
                previous_level: previous,
                xp: r.profile.level.xp,
                sound: snd(sounds::LEVEL_UP),
            },
        );
    }
}

fn set_dnd_check(app: &AppHandle, on: bool) {
    if let Some(tray) = app.tray_handle_by_id(crate::TRAY_ID) {
        let _ = tray.get_item(MENU_DND).set_selected(on);
    }
}

fn apply_dnd(app: &AppHandle, rt: &BreaksRuntime, enabled: bool, until: Option<i64>) {
    let state = &rt.app_state;
    let mut cfg = lock(&state.config);
    cfg.breaks.dnd = DndConfig {
        enabled,
        until: if enabled { until } else { None },
    };
    state.save_config(&cfg);
    set_dnd_check(app, enabled);
    log::info!(
        "breaks: do not disturb {}",
        if enabled { "on" } else { "off" }
    );
}

fn act(
    app: &AppHandle,
    rt: &BreaksRuntime,
    f: impl FnOnce(
        &mut Scheduler,
        i64,
    ) -> Result<Vec<Effect>, logagent_community::breaks::scheduler::ActionError>,
) -> Result<BreakStateDto, String> {
    let fx = f(&mut lock(&rt.scheduler), now_ms()).map_err(|e| e.to_string())?;
    handle_effects(app, rt, fx);
    let dto = state_dto(rt);
    let _ = app.emit_all("break-state", dto.clone());
    Ok(dto)
}

// Tray -----------------------------------------------------------------

pub fn tray_items(dnd_on: bool, lang: Lang) -> [CustomMenuItem; 2] {
    let mut dnd = CustomMenuItem::new(MENU_DND, i18n::text(lang, Text::DoNotDisturb));
    dnd.selected = dnd_on;
    [
        CustomMenuItem::new(MENU_BREAK_NOW, i18n::text(lang, Text::BreakNow)),
        dnd,
    ]
}

pub fn retitle_tray(app: &AppHandle, lang: Lang) {
    if let Some(tray) = app.tray_handle_by_id(crate::TRAY_ID) {
        let _ = tray
            .get_item(MENU_BREAK_NOW)
            .set_title(i18n::text(lang, Text::BreakNow));
        let _ = tray
            .get_item(MENU_DND)
            .set_title(i18n::text(lang, Text::DoNotDisturb));
    }
}

/// Returns true when the id belonged to a break item.
pub fn on_tray_item(app: &AppHandle, id: &str) -> bool {
    let Some(rt) = app.try_state::<Arc<BreaksRuntime>>() else {
        return false;
    };
    let rt = rt.inner().clone();
    match id {
        MENU_BREAK_NOW => {
            let kind = lock(&rt.scheduler)
                .next_due()
                .map_or(BreakKind::Short, |(k, _)| k);
            if let Err(err) = act(app, &rt, |s, now| s.start_now(kind, now)) {
                log::warn!("breaks: break now: {err}");
            }
            true
        }
        MENU_DND => {
            let on = lock(&rt.app_state.config).breaks.dnd.is_active(now_ms());
            apply_dnd(app, &rt, !on, None);
            true
        }
        _ => false,
    }
}

// Commands -------------------------------------------------------------

type Rt<'a> = State<'a, Arc<BreaksRuntime>>;

#[tauri::command]
pub fn get_break_state(rt: Rt<'_>) -> BreakStateDto {
    state_dto(&rt)
}

#[tauri::command]
pub fn postpone_break(app: AppHandle, rt: Rt<'_>) -> Result<BreakStateDto, String> {
    act(&app, &rt, |s, now| s.postpone(now))
}

#[tauri::command]
pub fn skip_break(app: AppHandle, rt: Rt<'_>) -> Result<BreakStateDto, String> {
    act(&app, &rt, |s, now| s.skip(now))
}

#[tauri::command]
pub fn finish_break(app: AppHandle, rt: Rt<'_>) -> Result<BreakStateDto, String> {
    act(&app, &rt, |s, now| s.finish(now))
}

#[tauri::command]
pub fn start_break_now(app: AppHandle, rt: Rt<'_>, kind: String) -> Result<BreakStateDto, String> {
    let kind = BreakKind::parse(&kind).ok_or_else(|| format!("unknown break kind: {kind}"))?;
    act(&app, &rt, |s, now| s.start_now(kind, now))
}

/// `until`: Unix milliseconds, or null for "until turned off".
#[tauri::command]
pub fn set_dnd(app: AppHandle, rt: Rt<'_>, enabled: bool, until: Option<i64>) -> BreakStateDto {
    apply_dnd(&app, &rt, enabled, until);
    let dto = state_dto(&rt);
    let _ = app.emit_all("break-state", dto.clone());
    dto
}

#[tauri::command]
pub fn get_break_history(rt: Rt<'_>, start: i64, end: i64) -> Result<Vec<HistoryRow>, String> {
    rt.app_state
        .db
        .break_history(start, end)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_break_stats(rt: Rt<'_>, start: i64, end: i64) -> Result<BreakStats, String> {
    rt.app_state
        .db
        .break_stats(start, end)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_profile(rt: Rt<'_>) -> Result<Profile, String> {
    let cfg = lock(&rt.app_state.config).gamification.clone();
    engine::read_profile(&rt.app_state.db, &cfg, &chrono::Local, now_ms())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_achievements(rt: Rt<'_>) -> Result<Vec<AchievementView>, String> {
    let cfg = lock(&rt.app_state.config).gamification.clone();
    engine::achievement_views(&rt.app_state.db, &cfg, &chrono::Local, now_ms())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_xp_history(rt: Rt<'_>, start: i64, end: i64) -> Result<Vec<XpEntry>, String> {
    rt.app_state
        .db
        .xp_history(start, end)
        .map_err(|e| e.to_string())
}
