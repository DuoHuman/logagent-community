//! Operating-system probes used by the recorder. Each platform module
//! exposes the same four functions; all of them are cheap, synchronous
//! polls.

/// What the OS reports about the active window.
#[derive(Debug, Clone, PartialEq)]
pub struct RawWindow {
    /// Executable file name, e.g. `chrome.exe`.
    pub app: String,
    pub exe_path: Option<String>,
    pub process_id: Option<u32>,
    pub title: String,
}

#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
pub use self::windows::{foreground_is_fullscreen, foreground_window, idle_ms, session_locked};

#[cfg(not(target_os = "windows"))]
mod unsupported;
#[cfg(not(target_os = "windows"))]
pub use self::unsupported::{foreground_is_fullscreen, foreground_window, idle_ms, session_locked};

/// True when this build can actually observe the active window.
pub const SUPPORTED: bool = cfg!(target_os = "windows");

#[cfg(all(test, target_os = "windows"))]
mod tests {
    /// Calls the real, read-only OS probes. Ignored by default because it
    /// needs an interactive desktop session: `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn windows_probes_answer_in_an_interactive_session() {
        let idle = super::idle_ms().expect("GetLastInputInfo");
        assert!(idle >= 0);
        assert!(!super::session_locked());
        // GetForegroundWindow is NULL when no desktop window has focus (for
        // example in a service or a detached console); then there is
        // nothing to check.
        let window = super::foreground_window();
        if let Some(w) = &window {
            assert!(!w.app.is_empty());
            assert!(w.exe_path.is_some(), "{w:?}");
        }
        let fullscreen = super::foreground_is_fullscreen();
        eprintln!("probe: idle={idle}ms fullscreen={fullscreen} window={window:?}");
    }
}
