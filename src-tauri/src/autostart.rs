//! Start with the operating system. Each platform gets one entry that
//! belongs to this edition only:
//!
//! * Windows: `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`,
//!   value `LogAgent Community`;
//! * macOS: `~/Library/LaunchAgents/org.logagent.community.plist`;
//! * Linux: `~/.config/autostart/logagent-community.desktop`.
//!
//! The entry starts the app with `--minimized`.

use std::path::PathBuf;

pub const MINIMIZED_FLAG: &str = "--minimized";
#[cfg(target_os = "windows")]
const RUN_VALUE_NAME: &str = "LogAgent Community";
#[cfg(target_os = "macos")]
const LAUNCH_AGENT_LABEL: &str = crate::APP_IDENTIFIER;
#[cfg(target_os = "linux")]
const DESKTOP_FILE: &str = "logagent-community.desktop";

fn current_exe() -> std::io::Result<PathBuf> {
    std::env::current_exe()
}

/// The command line stored in the OS entry.
pub fn launch_command(exe: &std::path::Path) -> String {
    format!("\"{}\" {}", exe.display(), MINIMIZED_FLAG)
}

#[cfg(target_os = "windows")]
pub fn set_enabled(enabled: bool) -> std::io::Result<()> {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_SET_VALUE};
    use winreg::RegKey;
    let run = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(
        r"Software\Microsoft\Windows\CurrentVersion\Run",
        KEY_SET_VALUE,
    )?;
    if enabled {
        run.set_value(RUN_VALUE_NAME, &launch_command(&current_exe()?))
    } else {
        match run.delete_value(RUN_VALUE_NAME) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            other => other,
        }
    }
}

#[cfg(target_os = "windows")]
pub fn is_enabled() -> bool {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")
        .and_then(|k| k.get_value::<String, _>(RUN_VALUE_NAME))
        .is_ok()
}

#[cfg(target_os = "macos")]
fn entry_path() -> Option<PathBuf> {
    dirs::home_dir().map(|h| {
        h.join("Library/LaunchAgents")
            .join(format!("{LAUNCH_AGENT_LABEL}.plist"))
    })
}

#[cfg(target_os = "macos")]
fn entry_contents(exe: &std::path::Path) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\"><dict>\n<key>Label</key><string>{LAUNCH_AGENT_LABEL}</string>\n<key>ProgramArguments</key><array><string>{}</string><string>{MINIMIZED_FLAG}</string></array>\n<key>RunAtLoad</key><true/>\n</dict></plist>\n",
        exe.display()
    )
}

#[cfg(target_os = "linux")]
fn entry_path() -> Option<PathBuf> {
    dirs::config_dir().map(|c| c.join("autostart").join(DESKTOP_FILE))
}

#[cfg(target_os = "linux")]
fn entry_contents(exe: &std::path::Path) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName=LogAgent Community\nExec={}\nX-GNOME-Autostart-enabled=true\n",
        launch_command(exe)
    )
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
pub fn set_enabled(enabled: bool) -> std::io::Result<()> {
    let path = entry_path().ok_or_else(|| std::io::Error::other("no home directory"))?;
    if enabled {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, entry_contents(&current_exe()?))
    } else {
        match std::fs::remove_file(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            other => other,
        }
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
pub fn is_enabled() -> bool {
    entry_path().map(|p| p.exists()).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_quotes_the_path_and_starts_minimized() {
        let cmd = launch_command(std::path::Path::new(
            r"C:\Program Files\LogAgent Community\logagent-community.exe",
        ));
        assert!(cmd.starts_with('"'));
        assert!(cmd.ends_with(MINIMIZED_FLAG));
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn entry_name_is_edition_specific() {
        assert_eq!(RUN_VALUE_NAME, "LogAgent Community");
    }
}
