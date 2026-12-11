//! Toasts for unlocked achievements and new levels.
//!
//! While the main window is on screen, the toast is drawn inside it (event
//! `progress-toast`). While it is hidden in the tray, a small popup window
//! (`toast.html`) appears at the top right of the primary screen without
//! taking the focus, and closes itself after a few seconds. Clicking a
//! toast opens Achievements. `gamification.toasts` turns both off; sounds
//! are separate (`breaks.sounds`).

use crate::{lock, AppState};
use logagent_community::gamification::achievements::Def;
use logagent_community::gamification::toast::{self, ProgressToast, ToastTarget};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, State, WindowBuilder, WindowUrl};

const POPUP: &str = "toast";
const POPUP_W: f64 = 360.0;
const POPUP_H: f64 = 104.0;
const POPUP_MARGIN: f64 = 16.0;
const POPUP_SECS: u64 = 6;
pub const EVENT: &str = "progress-toast";

#[derive(Default)]
pub struct Toasts {
    seq: AtomicU64,
    /// The toast the popup shows.
    current: Mutex<Option<ProgressToast>>,
}

fn main_on_screen(app: &AppHandle) -> bool {
    app.get_window("main")
        .is_some_and(|w| w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false))
}

fn next_seq(app: &AppHandle) -> u64 {
    app.state::<Arc<Toasts>>()
        .seq
        .fetch_add(1, Ordering::SeqCst)
        + 1
}

fn lang(app: &AppHandle) -> logagent_community::i18n::Lang {
    lock(&app.state::<Arc<AppState>>().config).lang()
}

pub fn achievement(app: &AppHandle, def: &Def) {
    let t = ProgressToast::achievement(next_seq(app), def, lang(app));
    notify(app, t, false);
}

pub fn level_up(app: &AppHandle, level: u32, xp: i64) {
    let t = ProgressToast::level_up(next_seq(app), level, xp, lang(app));
    notify(app, t, false);
}

/// `force`: show even with toasts off (the preview button in Settings).
fn notify(app: &AppHandle, t: ProgressToast, force: bool) {
    let (progress, toasts) = {
        let state = app.state::<Arc<AppState>>();
        let cfg = lock(&state.config);
        (cfg.gamification.enabled, cfg.gamification.toasts)
    };
    let on_screen = main_on_screen(app);
    let target = if force {
        toast::target(true, true, on_screen)
    } else {
        toast::target(progress, toasts, on_screen)
    };
    log::info!("toast: {} {} -> {target:?}", t.id, t.seq);
    match target {
        ToastTarget::None => {}
        ToastTarget::InApp => {
            let _ = app.emit_to("main", EVENT, &t);
        }
        ToastTarget::Popup => show_popup(app, t),
    }
}

fn show_popup(app: &AppHandle, t: ProgressToast) {
    let seq = t.seq;
    *lock(&app.state::<Arc<Toasts>>().current) = Some(t.clone());
    let app = app.clone();
    // Window calls off the main thread (see breaks_app).
    std::thread::spawn(move || {
        let w = match app.get_window(POPUP) {
            Some(w) => w,
            None => match WindowBuilder::new(&app, POPUP, WindowUrl::App("toast.html".into()))
                .title("LogAgent")
                .decorations(false)
                .always_on_top(true)
                .skip_taskbar(true)
                .resizable(false)
                .focused(false)
                .visible(false)
                .inner_size(POPUP_W, POPUP_H)
                .build()
            {
                Ok(w) => w,
                Err(err) => {
                    log::error!("toast: cannot open the popup: {err}");
                    return;
                }
            },
        };
        let monitor = w
            .primary_monitor()
            .ok()
            .flatten()
            .or_else(|| w.current_monitor().ok().flatten());
        if let Some(m) = monitor {
            let scale = m.scale_factor();
            let size = PhysicalSize::new((POPUP_W * scale) as u32, (POPUP_H * scale) as u32);
            let x = m.position().x + m.size().width as i32
                - size.width as i32
                - (POPUP_MARGIN * scale) as i32;
            let y = m.position().y + (POPUP_MARGIN * scale) as i32;
            let _ = w.set_size(size);
            let _ = w.set_position(PhysicalPosition::new(x, y));
        }
        let _ = w.emit(EVENT, &t);
        let _ = w.show();
        std::thread::sleep(Duration::from_secs(POPUP_SECS));
        hide_popup_if(&app, Some(seq));
    });
}

/// Hide the popup if it still shows toast `seq` (any toast for `None`).
fn hide_popup_if(app: &AppHandle, seq: Option<u64>) {
    let toasts = app.state::<Arc<Toasts>>();
    let mut current = lock(&toasts.current);
    if seq.is_none() || current.as_ref().map(|t| t.seq) == seq {
        *current = None;
        if let Some(w) = app.get_window(POPUP) {
            let _ = w.hide();
        }
    }
}

pub fn is_popup(label: &str) -> bool {
    label == POPUP
}

/// The popup was closed (Alt+F4): just hide it.
pub fn on_popup_closed(app: &AppHandle) {
    hide_popup_if(app, None);
}

type T<'a> = State<'a, Arc<Toasts>>;

/// What the popup shows (it asks on load, then follows the event).
#[tauri::command]
pub fn get_progress_toast(toasts: T<'_>) -> Option<ProgressToast> {
    lock(&toasts.current).clone()
}

/// A click on a toast: open the main window on Achievements.
#[tauri::command]
pub fn open_achievements(app: AppHandle) {
    hide_popup_if(&app, None);
    crate::show_main(&app);
    let _ = app.emit_to("main", "navigate", "achievements");
}

#[tauri::command]
pub fn dismiss_progress_toast(app: AppHandle) {
    hide_popup_if(&app, None);
}

/// Settings → Notifications: show a sample toast where a real one would
/// go (inside the window now; the popup when the window is hidden).
/// `delay_secs` lets the user hide the window first.
#[tauri::command]
pub fn preview_progress_toast(app: AppHandle, delay_secs: Option<u64>) {
    let delay = delay_secs.unwrap_or(0).min(30);
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(delay));
        let Some(def) = logagent_community::gamification::achievements::find("first_break") else {
            return;
        };
        let t = ProgressToast::achievement(next_seq(&app), def, lang(&app));
        notify(&app, t, true);
    });
}
