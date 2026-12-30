//! Quick panel: a small, touch-friendly panel of everyday actions, docked on a
//! display chosen in the settings and opened from the tray menu or a global
//! hotkey.
//!
//! The pure parts (what the panel shows and what a press does) are in
//! [`model`]; the window itself is `displaywise_platform::panel_host`;
//! [`controller`] joins the two on one thread.

#[cfg(windows)]
mod controller;
#[cfg(all(test, windows))]
mod e2e;
#[cfg(test)]
pub(crate) mod fake;
pub mod model;
#[cfg(all(test, windows))]
mod snapshot;

#[cfg(windows)]
pub use controller::PanelHandle;

use crate::config::Config;

/// The part of the configuration the panel works with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PanelSettings {
    pub enabled: bool,
    /// Device name of the dock display; empty means the primary display.
    pub display: String,
    /// Hotkey text, for example `Ctrl+Alt+P`.
    pub hotkey: String,
    /// Screenshot folder; empty means the default folder.
    pub screenshot_dir: String,
    /// `appearance.theme` and `appearance.accent`; an open panel is drawn
    /// again when they change.
    pub appearance: displaywise_platform::theme::Preferences,
}

impl PanelSettings {
    pub fn from_config(config: &Config) -> PanelSettings {
        PanelSettings {
            enabled: config.panel.enabled,
            display: config.panel.display.clone(),
            hotkey: config.hotkeys.quick_panel.clone(),
            screenshot_dir: config.panel.screenshot_dir.clone(),
            appearance: config.appearance.preferences(),
        }
    }
}

/// The hotkeys of the other features, which the panel hotkey must not repeat.
/// The leftover overlay hotkey is not one of them (DW-D21 c). The settings
/// window checks the same pairs through its hotkey rows.
#[cfg(test)]
pub fn other_hotkeys(config: &Config) -> [&str; 1] {
    [config.hotkeys.lock_cursor.as_str()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_follow_the_configuration() {
        let mut config = Config::default();
        config.panel.display = "D2".to_owned();
        config.panel.screenshot_dir = "X".to_owned();
        config.hotkeys.quick_panel = "F9".to_owned();
        let s = PanelSettings::from_config(&config);
        assert!(s.enabled);
        assert_eq!((s.display.as_str(), s.hotkey.as_str()), ("D2", "F9"));
        assert_eq!(s.screenshot_dir, "X");
    }

    #[test]
    fn the_panel_follows_the_theme_setting_and_windows_for_system() {
        use crate::config::ThemeChoice;
        use displaywise_platform::theme::{FixedValues, Theme};
        for windows_light in [true, false] {
            let system = FixedValues {
                light_mode: Some(windows_light),
                ..FixedValues::default()
            };
            for (choice, dark) in [
                (ThemeChoice::Light, false),
                (ThemeChoice::Dark, true),
                (ThemeChoice::System, !windows_light),
            ] {
                let mut config = Config::default();
                config.appearance.theme = choice;
                let s = PanelSettings::from_config(&config);
                assert_eq!(
                    Theme::resolve(s.appearance, &system).dark,
                    dark,
                    "{choice:?} with Windows light {windows_light}"
                );
            }
        }
    }

    #[test]
    fn the_leftover_overlay_hotkey_is_no_conflict() {
        let mut config = Config::default();
        config.hotkeys.quick_panel = config.hotkeys.overlay_toggle.clone();
        assert!(displaywise_platform::hotkey::validate(
            &config.hotkeys.quick_panel,
            &other_hotkeys(&config)
        )
        .is_ok());
        assert_eq!(
            crate::cursor::other_hotkeys(&Config::default()),
            ["Ctrl+Alt+P"]
        );
    }

    #[test]
    fn the_default_hotkey_does_not_clash() {
        let config = Config::default();
        assert!(displaywise_platform::hotkey::validate(
            &config.hotkeys.quick_panel,
            &other_hotkeys(&config)
        )
        .is_ok());
    }
}
