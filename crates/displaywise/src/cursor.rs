//! Cursor tools: hold the cursor on one display, and show a ring around the
//! cursor after a shake.
//!
//! [`engine`] holds the logic over the platform trait and is tested with a
//! fake platform. `controller` runs it on a thread together with the window
//! that reports the hotkey, session changes and display changes.

#[cfg(windows)]
mod controller;
#[cfg(all(test, windows))]
mod e2e;
pub mod engine;

use crate::config::Config;

#[cfg(windows)]
pub use controller::CursorHandle;

/// The part of the configuration the cursor tools work with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CursorSettings {
    /// The lock may be used.
    pub lock_enabled: bool,
    /// Lock hotkey text, for example `Ctrl+Alt+L`.
    pub hotkey: String,
    /// Shake to locate is on.
    pub shake_enabled: bool,
    /// Shake sensitivity, 1 to 10.
    pub shake_sensitivity: u32,
}

impl CursorSettings {
    pub fn from_config(config: &Config) -> CursorSettings {
        CursorSettings {
            lock_enabled: config.cursor.lock_enabled,
            hotkey: config.hotkeys.lock_cursor.clone(),
            shake_enabled: config.cursor.shake_enabled,
            shake_sensitivity: config.cursor.sensitivity(),
        }
    }
}

/// The hotkeys of the other features, which the lock hotkey must not repeat.
/// The leftover overlay hotkey is not one of them (DW-D21 c). The settings
/// window checks the same pairs through its hotkey rows.
#[cfg(test)]
pub fn other_hotkeys(config: &Config) -> [&str; 1] {
    [config.hotkeys.quick_panel.as_str()]
}

/// What the tools report to the settings window, the tray and the panel.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CursorInfo {
    /// The lock may be used (it is turned on in the settings).
    pub lock_enabled: bool,
    /// Device name of the display the cursor is held on.
    pub locked_display: Option<String>,
    /// Text about the hotkey: empty when fine.
    pub hotkey_status: String,
    /// The last problem with the lock: empty when fine.
    pub lock_error: String,
    /// Number of highlight rings shown so far.
    pub highlights: u32,
}

impl CursorInfo {
    /// True while the cursor is held.
    pub fn locked(&self) -> bool {
        self.locked_display.is_some()
    }

    /// Text for the tray tooltip.
    pub fn tooltip(&self) -> String {
        match &self.locked_display {
            Some(name) => format!("DisplayWise - cursor locked to {name}"),
            None => "DisplayWise".to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_follow_the_configuration() {
        let mut config = Config::default();
        config.hotkeys.lock_cursor = "F8".to_owned();
        config.cursor.shake_enabled = false;
        config.cursor.shake_sensitivity = 99;
        let s = CursorSettings::from_config(&config);
        assert!(s.lock_enabled && !s.shake_enabled);
        assert_eq!((s.hotkey.as_str(), s.shake_sensitivity), ("F8", 10));
    }

    #[test]
    fn the_default_hotkey_does_not_clash() {
        let config = Config::default();
        assert!(displaywise_platform::hotkey::validate(
            &config.hotkeys.lock_cursor,
            &other_hotkeys(&config)
        )
        .is_ok());
    }

    #[test]
    fn the_tooltip_names_the_locked_display() {
        let mut info = CursorInfo::default();
        assert_eq!(info.tooltip(), "DisplayWise");
        info.locked_display = Some("DISPLAY2".to_owned());
        assert!(info.locked() && info.tooltip().contains("DISPLAY2"));
    }
}
