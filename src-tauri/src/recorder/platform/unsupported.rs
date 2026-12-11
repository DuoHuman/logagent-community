//! macOS and Linux: not implemented yet.
//!
//! The application builds and runs (tray, database, ActivityWatch server),
//! but the recorder sees no active window, so nothing is recorded. Ports
//! planned: macOS via `NSWorkspace.frontmostApplication` +
//! `CGEventSourceSecondsSinceLastEventType`; Linux/X11 via
//! `_NET_ACTIVE_WINDOW` + the XScreenSaver idle query.

use super::RawWindow;

pub fn foreground_window() -> Option<RawWindow> {
    None
}

pub fn idle_ms() -> Option<i64> {
    None
}

pub fn session_locked() -> bool {
    false
}

pub fn foreground_is_fullscreen() -> bool {
    false
}
