//! Tauri commands that change `config.json` from the Settings screen.
//!
//! Each one checks the input (`logagent_community::settings`), saves the
//! file and only then makes the change the running config, then applies it
//! live: the recorder takes the new privacy and away settings, the break
//! scheduler the new schedule. Every command returns the config as saved.

use super::{breaks_app, lock, AppState};
use logagent_community::config::Config;
use logagent_community::settings::{self, BreakSettings, PrivacySettings};
use std::sync::Arc;
use tauri::{AppHandle, State};

type S<'a> = State<'a, Arc<AppState>>;

/// Change a copy, save it, then swap it in. A refused or unsaved change
/// leaves the running config as it was.
fn change(
    state: &AppState,
    f: impl FnOnce(&mut Config) -> Result<(), String>,
) -> Result<Config, String> {
    let mut cfg = lock(&state.config);
    let mut next = cfg.clone();
    f(&mut next)?;
    next.save(&state.paths.config_file())
        .map_err(|e| format!("cannot save config.json: {e}"))?;
    *cfg = next.clone();
    Ok(next)
}

fn apply_to_recorder(state: &AppState, cfg: &Config) {
    state
        .recorder
        .update_settings(cfg.tracking.clone(), &cfg.privacy);
}

#[tauri::command]
pub fn update_break_settings(
    app: AppHandle,
    state: S<'_>,
    settings: BreakSettings,
) -> Result<Config, String> {
    let cfg = change(&state, |c| settings::apply_breaks(c, &settings))?;
    // The config lock is released here; the scheduler takes it over now
    // instead of on the next tick.
    breaks_app::config_changed(&app);
    Ok(cfg)
}

#[tauri::command]
pub fn set_gamification_enabled(state: S<'_>, enabled: bool) -> Result<Config, String> {
    change(&state, |c| {
        settings::apply_gamification(c, enabled);
        Ok(())
    })
}

#[tauri::command]
pub fn update_privacy_settings(state: S<'_>, settings: PrivacySettings) -> Result<Config, String> {
    let cfg = change(&state, |c| settings::apply_privacy(c, &settings))?;
    apply_to_recorder(&state, &cfg);
    Ok(cfg)
}

#[tauri::command]
pub fn set_afk_threshold(state: S<'_>, secs: u64) -> Result<Config, String> {
    let cfg = change(&state, |c| settings::apply_afk_threshold(c, secs))?;
    apply_to_recorder(&state, &cfg);
    Ok(cfg)
}

/// `language`: "system", "en" or "ru". The tray and the break window follow
/// at once.
#[tauri::command]
pub fn set_language(app: AppHandle, state: S<'_>, language: String) -> Result<Config, String> {
    let cfg = change(&state, |c| settings::apply_language(c, &language))?;
    super::retitle_tray(&app, &state);
    breaks_app::config_changed(&app);
    Ok(cfg)
}

#[tauri::command]
pub fn set_onboarding_completed(state: S<'_>, completed: bool) -> Result<Config, String> {
    change(&state, |c| {
        settings::apply_onboarding_completed(c, completed);
        Ok(())
    })
}

/// `kind`: "micro", "short" or "long". The full-screen break for that kind
/// (`breaks.fullscreen`), from the next break on.
#[tauri::command]
pub fn set_break_fullscreen(
    app: AppHandle,
    state: S<'_>,
    kind: String,
    enabled: bool,
) -> Result<Config, String> {
    let cfg = change(&state, |c| {
        settings::apply_break_fullscreen(c, &kind, enabled)
    })?;
    breaks_app::config_changed(&app);
    Ok(cfg)
}

/// Save the port the ActivityWatch API now listens on (called by
/// `set_activitywatch_port` after the new port is bound).
pub fn save_activitywatch_port(state: &AppState, port: u16) -> Result<Config, String> {
    change(state, |c| settings::apply_activitywatch_port(c, port))
}

/// Toasts for achievements and new levels (`gamification.toasts`).
#[tauri::command]
pub fn set_progress_toasts(state: S<'_>, enabled: bool) -> Result<Config, String> {
    change(&state, |c| {
        settings::apply_progress_toasts(c, enabled);
        Ok(())
    })
}
