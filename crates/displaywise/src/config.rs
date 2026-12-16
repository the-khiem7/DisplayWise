//! User configuration stored as TOML.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Current version of the configuration file layout.
pub const CONFIG_VERSION: u32 = 1;

/// Errors from reading or writing the configuration.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    /// The file could not be read or written.
    #[error("config file access failed: {0}")]
    Io(#[from] std::io::Error),
    /// The file is not valid configuration TOML.
    #[error("config file is invalid: {0}")]
    Parse(#[from] toml::de::Error),
    /// The configuration could not be turned into TOML.
    #[error("config could not be serialized: {0}")]
    Serialize(#[from] toml::ser::Error),
}

/// Global hotkeys, written as text such as `Ctrl+Alt+Space`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hotkeys {
    /// Shows or hides the window switcher overlay.
    pub overlay_toggle: String,
    /// Locks or releases the cursor on the current display.
    pub lock_cursor: String,
}

impl Default for Hotkeys {
    fn default() -> Self {
        Self {
            overlay_toggle: "Ctrl+Alt+Space".to_owned(),
            lock_cursor: "Ctrl+Alt+L".to_owned(),
        }
    }
}

/// Application configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Layout version of the file.
    pub version: u32,
    /// Global hotkeys.
    pub hotkeys: Hotkeys,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: CONFIG_VERSION,
            hotkeys: Hotkeys::default(),
        }
    }
}

impl Config {
    /// Default location: `config.toml` in the `DisplayWise` folder of the
    /// user's roaming application data.
    pub fn default_path() -> Option<PathBuf> {
        dirs::config_dir().map(|dir| dir.join("DisplayWise").join("config.toml"))
    }

    /// Loads the configuration; a missing file yields the defaults.
    pub fn load_from(path: &Path) -> Result<Self, ConfigError> {
        match std::fs::read_to_string(path) {
            Ok(text) => Ok(toml::from_str(&text)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.into()),
        }
    }

    /// Saves the configuration, creating the folder when needed.
    pub fn save_to(&self, path: &Path) -> Result<(), ConfigError> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = toml::to_string_pretty(self)?;
        let tmp = path.with_extension("toml.tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_in_temp_dir() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("config.toml");
        let mut config = Config::default();
        config.hotkeys.lock_cursor = "Ctrl+Shift+K".to_owned();
        config.save_to(&path).unwrap();
        assert_eq!(Config::load_from(&path).unwrap(), config);
    }

    #[test]
    fn missing_file_gives_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let loaded = Config::load_from(&dir.path().join("none.toml")).unwrap();
        assert_eq!(loaded, Config::default());
        assert_eq!(loaded.hotkeys.overlay_toggle, "Ctrl+Alt+Space");
        assert_eq!(loaded.hotkeys.lock_cursor, "Ctrl+Alt+L");
    }

    #[test]
    fn partial_file_fills_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, "[hotkeys]\nlock_cursor = \"F9\"\n").unwrap();
        let loaded = Config::load_from(&path).unwrap();
        assert_eq!(loaded.version, CONFIG_VERSION);
        assert_eq!(loaded.hotkeys.lock_cursor, "F9");
        assert_eq!(loaded.hotkeys.overlay_toggle, "Ctrl+Alt+Space");
    }

    #[test]
    fn invalid_file_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, "version = \"x\"").unwrap();
        assert!(matches!(
            Config::load_from(&path),
            Err(ConfigError::Parse(_))
        ));
    }
}
