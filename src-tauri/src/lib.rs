//! LogAgent Community: a local activity recorder with an
//! ActivityWatch-compatible HTTP endpoint.
//!
//! The library holds everything that can be tested without a window:
//! storage, the recorder state machine, privacy filters, the AW server and
//! the usage query. `main.rs` wires it into a Tauri tray application.

pub mod autostart;
pub mod aw_server;
pub mod breaks;
pub mod config;
pub mod db;
pub mod gamification;
pub mod i18n;
pub mod logging;
pub mod paths;
pub mod recorder;
pub mod settings;
pub mod single_instance;
pub mod time;

/// Product name shown in the tray, window titles and OS integration.
pub const PRODUCT_NAME: &str = "LogAgent Community";
/// Reverse-DNS identifier (must match `tauri.conf.json`).
pub const APP_IDENTIFIER: &str = "org.logagent.community";
