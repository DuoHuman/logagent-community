//! Where LogAgent Community keeps its files.
//!
//! Everything lives under one base directory that belongs to this edition
//! only, so it can never touch another application's data:
//!
//! * Windows: `%LOCALAPPDATA%\LogAgentCommunity`
//! * macOS:   `~/Library/Application Support/LogAgentCommunity`
//! * Linux:   `$XDG_DATA_HOME/logagent-community` (usually `~/.local/share`)
//!
//! `LOGAGENT_COMMUNITY_HOME` overrides the base directory (tests, portable
//! installs).

use std::path::PathBuf;

pub const HOME_ENV: &str = "LOGAGENT_COMMUNITY_HOME";

#[cfg(target_os = "linux")]
const DIR_NAME: &str = "logagent-community";
#[cfg(not(target_os = "linux"))]
const DIR_NAME: &str = "LogAgentCommunity";

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub base: PathBuf,
}

impl AppPaths {
    pub fn resolve() -> Self {
        if let Some(custom) = std::env::var_os(HOME_ENV).filter(|v| !v.is_empty()) {
            return Self::at(PathBuf::from(custom));
        }
        let root = dirs::data_local_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        Self::at(root.join(DIR_NAME))
    }

    pub fn at(base: PathBuf) -> Self {
        Self { base }
    }

    pub fn config_file(&self) -> PathBuf {
        self.base.join("config.json")
    }

    pub fn data_dir(&self) -> PathBuf {
        self.base.join("data")
    }

    pub fn database_file(&self) -> PathBuf {
        self.data_dir().join("community.db")
    }

    pub fn log_dir(&self) -> PathBuf {
        self.base.join("logs")
    }

    pub fn lock_file(&self) -> PathBuf {
        self.base.join("instance.lock")
    }

    pub fn ensure(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(self.data_dir())?;
        std::fs::create_dir_all(self.log_dir())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_files_stay_under_the_base_directory() {
        let paths = AppPaths::at(PathBuf::from("base"));
        for p in [
            paths.config_file(),
            paths.database_file(),
            paths.log_dir(),
            paths.lock_file(),
        ] {
            assert!(p.starts_with("base"), "{}", p.display());
        }
    }

    #[test]
    fn default_directory_name_is_edition_specific() {
        assert!(DIR_NAME.to_ascii_lowercase().contains("community"));
    }
}
