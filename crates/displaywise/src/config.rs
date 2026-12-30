//! User configuration stored as TOML.

use crate::groups::Group;
use crate::switcher::SwitcherSettings;
use displaywise_platform::shake;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Current version of the configuration file layout.
/// Version 2 added app groups, version 3 the quick panel, version 4 the cursor tools.
/// Version 5 dropped the halves and quarters options of the window switcher: the drag panel
/// always offers every layout. Old files still load; the two keys are read and ignored.
/// Version 6 added the appearance section and the first run flag. A file of an older version
/// comes from a person who already used the app, so it counts as past the first run.
pub const CONFIG_VERSION: u32 = 6;

/// The app mode setting: follow Windows, or always light or dark.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeChoice {
    #[default]
    System,
    Light,
    Dark,
}

/// Where the accent colour comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AccentChoice {
    /// The Windows accent colour, the brand teal when it cannot be used.
    #[default]
    System,
    /// Always the DisplayWise teal.
    Brand,
}

/// Look of the settings window and the panels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Appearance {
    pub theme: ThemeChoice,
    pub accent: AccentChoice,
}

impl Appearance {
    /// The theme preferences these settings stand for.
    pub fn preferences(&self) -> displaywise_platform::theme::Preferences {
        use displaywise_platform::theme::{AccentSource, AppMode, Preferences};
        Preferences {
            mode: match self.theme {
                ThemeChoice::System => AppMode::System,
                ThemeChoice::Light => AppMode::Light,
                ThemeChoice::Dark => AppMode::Dark,
            },
            accent: match self.accent {
                AccentChoice::System => AccentSource::System,
                AccentChoice::Brand => AccentSource::Brand,
            },
        }
    }
}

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
    /// Left over from the removed full-screen overlay (DW-D21 c): kept so older
    /// files load and write back unchanged, never registered, never shown and
    /// not checked for conflicts.
    pub overlay_toggle: String,
    /// Locks or releases the cursor on the current display.
    pub lock_cursor: String,
    /// Opens or closes the quick panel.
    pub quick_panel: String,
}

impl Default for Hotkeys {
    fn default() -> Self {
        Self {
            overlay_toggle: "Ctrl+Alt+Space".to_owned(),
            lock_cursor: "Ctrl+Alt+L".to_owned(),
            quick_panel: "Ctrl+Alt+P".to_owned(),
        }
    }
}

/// Window switcher: the panel shown while a window is dragged.
/// Files written by older versions may hold halves and quarters; they are ignored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SwitcherConfig {
    /// Show the panel while a window is dragged.
    pub enabled: bool,
}

impl Default for SwitcherConfig {
    fn default() -> Self {
        Self { enabled: true }
    }
}

impl SwitcherConfig {
    /// The settings the switcher thread works with; the drag panel takes its
    /// light or dark look from `appearance`.
    pub fn settings(&self, appearance: &Appearance) -> SwitcherSettings {
        SwitcherSettings {
            enabled: self.enabled,
            mode: appearance.preferences().mode,
        }
    }
}

/// App groups: settings that apply to every group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppGroupsConfig {
    /// Seconds to wait for the window of each application after it started.
    pub launch_timeout_secs: u32,
}

impl Default for AppGroupsConfig {
    fn default() -> Self {
        Self {
            launch_timeout_secs: 15,
        }
    }
}

/// Quick panel: the small panel of everyday actions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PanelConfig {
    /// Allow the panel to open from the tray menu and the hotkey.
    pub enabled: bool,
    /// Device name of the display the panel docks on; empty means the primary display.
    /// A display that is not connected falls back to the primary display.
    pub display: String,
    /// Folder for screenshots; empty means the DisplayWise folder inside the pictures folder.
    pub screenshot_dir: String,
}

impl Default for PanelConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            display: String::new(),
            screenshot_dir: String::new(),
        }
    }
}

/// Cursor tools: the display lock and shake to locate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CursorConfig {
    /// Allow the lock (hotkey, panel button, tray entry). Turning it off releases a lock.
    pub lock_enabled: bool,
    /// Show a ring around the cursor after the mouse is shaken.
    pub shake_enabled: bool,
    /// How easily a shake is noticed, from 1 (hard) to 10 (easy).
    pub shake_sensitivity: u32,
}

impl Default for CursorConfig {
    fn default() -> Self {
        Self {
            lock_enabled: true,
            shake_enabled: true,
            shake_sensitivity: shake::SENSITIVITY_DEFAULT,
        }
    }
}

impl CursorConfig {
    /// The sensitivity kept inside its range.
    pub fn sensitivity(&self) -> u32 {
        self.shake_sensitivity
            .clamp(shake::SENSITIVITY_MIN, shake::SENSITIVITY_MAX)
    }
}

/// Application configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Layout version of the file.
    pub version: u32,
    /// True once the welcome window was closed; it is shown only before that.
    pub first_run_seen: bool,
    /// Global hotkeys.
    pub hotkeys: Hotkeys,
    /// Window switcher.
    pub switcher: SwitcherConfig,
    /// Settings of app groups.
    pub app_groups: AppGroupsConfig,
    /// The quick panel.
    pub panel: PanelConfig,
    /// Cursor lock and shake to locate.
    pub cursor: CursorConfig,
    /// Theme and accent.
    pub appearance: Appearance,
    /// Saved app groups; there is no limit on their number.
    pub groups: Vec<Group>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: CONFIG_VERSION,
            hotkeys: Hotkeys::default(),
            switcher: SwitcherConfig::default(),
            app_groups: AppGroupsConfig::default(),
            panel: PanelConfig::default(),
            cursor: CursorConfig::default(),
            appearance: Appearance::default(),
            first_run_seen: false,
            groups: Vec::new(),
        }
    }
}

impl Config {
    /// Default location: `config.toml` in the `DisplayWise` folder of the
    /// user's roaming application data.
    pub fn default_path() -> Option<PathBuf> {
        dirs::config_dir().map(|dir| dir.join("DisplayWise").join("config.toml"))
    }

    /// Brings a file written by an older version up to the current layout.
    /// Sections added later are filled with their defaults while parsing; a
    /// file older than version 6 marks the first run as seen.
    fn migrated(mut self, had_version: bool) -> Self {
        if self.version < CONFIG_VERSION {
            if self.version < 6 && had_version {
                self.first_run_seen = true;
            }
            self.version = CONFIG_VERSION;
        }
        self
    }

    /// The defaults with the values a person may reset, keeping the app
    /// groups, the first run flag and the leftover overlay hotkey.
    pub fn reset_settings(&self) -> Self {
        let mut fresh = Self {
            groups: self.groups.clone(),
            first_run_seen: self.first_run_seen,
            ..Self::default()
        };
        fresh.hotkeys.overlay_toggle = self.hotkeys.overlay_toggle.clone();
        fresh
    }

    /// Loads the configuration; a missing file yields the defaults.
    pub fn load_from(path: &Path) -> Result<Self, ConfigError> {
        match std::fs::read_to_string(path) {
            Ok(text) => {
                let had_version = toml::from_str::<toml::Table>(&text)
                    .map(|t| t.contains_key("version"))
                    .unwrap_or(false);
                let parsed = toml::from_str::<Self>(&text)?;
                Ok(parsed.migrated(had_version))
            }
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
        config.switcher.enabled = false;
        config.save_to(&path).unwrap();
        let loaded = Config::load_from(&path).unwrap();
        assert_eq!(loaded, config);
        assert!(!loaded.switcher.enabled);
    }

    #[test]
    fn switcher_defaults_are_on() {
        let s = Config::default().switcher;
        assert!(s.enabled);
        assert!(s.settings(&Appearance::default()).enabled);
    }

    #[test]
    fn old_file_without_switcher_section_keeps_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, "version = 1\n[hotkeys]\nlock_cursor = \"F9\"\n").unwrap();
        assert_eq!(
            Config::load_from(&path).unwrap().switcher,
            SwitcherConfig::default()
        );
    }

    #[test]
    fn switcher_section_maps_to_settings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, "[switcher]\nenabled = false\n").unwrap();
        let c = Config::load_from(&path).unwrap();
        let s = c.switcher.settings(&c.appearance);
        assert!(!s.enabled);
        let dark = Appearance {
            theme: ThemeChoice::Dark,
            ..Appearance::default()
        };
        assert_eq!(
            c.switcher.settings(&dark).mode,
            displaywise_platform::theme::AppMode::Dark,
            "the drag panel gets appearance.theme"
        );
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

    fn sample_group(id: u64, name: &str) -> Group {
        use crate::groups::{DisplayKey, Entry, RelRect, ShowState};
        let entry = |exe: &str, state: ShowState, x: i32| Entry {
            exe_path: exe.to_owned(),
            args: vec!["--new-window".to_owned(), "my file.txt".to_owned()],
            show_state: state,
            dpi: 144,
            display: DisplayKey {
                name: "DISPLAY2".to_owned(),
                index: 1,
                width: 2560,
                height: 1440,
            },
            rect: RelRect {
                x,
                y: -20,
                width: 800,
                height: 600,
            },
        };
        Group {
            id,
            name: name.to_owned(),
            entries: vec![
                entry("C:\\Apps\\editor.exe", ShowState::Normal, 10),
                entry("C:\\Apps\\browser.exe", ShowState::Maximized, -30),
            ],
        }
    }

    #[test]
    fn groups_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let mut config = Config::default();
        config.app_groups.launch_timeout_secs = 25;
        config.groups = vec![sample_group(1, "Code"), sample_group(7, "Meeting \"A\"")];
        config.groups.push(Group {
            id: 9,
            name: "Empty".to_owned(),
            entries: Vec::new(),
        });
        config.save_to(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("[[groups]]") && text.contains("[[groups.entries]]"));
        assert_eq!(Config::load_from(&path).unwrap(), config);
    }

    #[test]
    fn old_version_one_file_is_migrated() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(
            &path,
            "version = 1\n[hotkeys]\nlock_cursor = \"F9\"\n[switcher]\nquarters = false\n",
        )
        .unwrap();
        let loaded = Config::load_from(&path).unwrap();
        assert_eq!(loaded.version, CONFIG_VERSION);
        assert!(loaded.groups.is_empty());
        assert_eq!(loaded.app_groups.launch_timeout_secs, 15);
        assert_eq!(loaded.hotkeys.lock_cursor, "F9");
        assert!(loaded.switcher.enabled);
        loaded.save_to(&path).unwrap();
        let again = Config::load_from(&path).unwrap();
        assert_eq!(again, loaded);
    }

    #[test]
    fn group_fields_missing_in_the_file_use_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(
            &path,
            "[[groups]]\nid = 3\nname = \"Min\"\n[[groups.entries]]\nexe_path = \"a.exe\"\n",
        )
        .unwrap();
        let g = &Config::load_from(&path).unwrap().groups[0];
        assert_eq!((g.id, g.name.as_str()), (3, "Min"));
        let e = &g.entries[0];
        assert!(e.args.is_empty() && e.dpi == 0);
        assert_eq!(e.show_state, crate::groups::ShowState::Normal);
        assert_eq!(e.rect, crate::groups::RelRect::default());
    }

    #[test]
    fn panel_defaults_are_enabled_on_the_primary_display() {
        let c = Config::default();
        assert!(c.panel.enabled);
        assert!(c.panel.display.is_empty() && c.panel.screenshot_dir.is_empty());
        assert_eq!(c.hotkeys.quick_panel, "Ctrl+Alt+P");
    }

    #[test]
    fn panel_settings_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let mut config = Config::default();
        config.panel.enabled = false;
        config.panel.display = "\\\\.\\DISPLAY2".to_owned();
        config.panel.screenshot_dir = "D:\\Shots \"x\"".to_owned();
        config.hotkeys.quick_panel = "Ctrl+Shift+F9".to_owned();
        config.save_to(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("[panel]") && text.contains("version = 6"));
        assert_eq!(Config::load_from(&path).unwrap(), config);
    }

    #[test]
    fn version_two_file_gets_the_panel_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(
            &path,
            "version = 2\n[hotkeys]\nlock_cursor = \"F9\"\n[app_groups]\nlaunch_timeout_secs = 20\n",
        )
        .unwrap();
        let loaded = Config::load_from(&path).unwrap();
        assert_eq!(loaded.version, CONFIG_VERSION);
        assert_eq!(loaded.panel, PanelConfig::default());
        assert_eq!(loaded.hotkeys.quick_panel, "Ctrl+Alt+P");
        assert_eq!(loaded.hotkeys.lock_cursor, "F9");
        assert_eq!(loaded.app_groups.launch_timeout_secs, 20);
    }

    #[test]
    fn cursor_defaults_are_on_with_middle_sensitivity() {
        let c = Config::default().cursor;
        assert!(c.lock_enabled && c.shake_enabled);
        assert_eq!(c.shake_sensitivity, 5);
        assert_eq!(Config::default().hotkeys.lock_cursor, "Ctrl+Alt+L");
    }

    #[test]
    fn cursor_settings_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let mut config = Config::default();
        config.cursor.lock_enabled = false;
        config.cursor.shake_enabled = false;
        config.cursor.shake_sensitivity = 9;
        config.hotkeys.lock_cursor = "Ctrl+Shift+F8".to_owned();
        config.save_to(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("[cursor]") && text.contains("shake_sensitivity = 9"));
        assert_eq!(Config::load_from(&path).unwrap(), config);
    }

    #[test]
    fn version_three_file_gets_the_cursor_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(
            &path,
            "version = 3\n[hotkeys]\nlock_cursor = \"F8\"\n[panel]\nenabled = false\n",
        )
        .unwrap();
        let loaded = Config::load_from(&path).unwrap();
        assert_eq!(loaded.version, CONFIG_VERSION);
        assert_eq!(loaded.cursor, CursorConfig::default());
        assert_eq!(loaded.hotkeys.lock_cursor, "F8");
        assert!(!loaded.panel.enabled);
    }

    #[test]
    fn partial_cursor_section_fills_the_other_fields() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, "[cursor]\nshake_enabled = false\n").unwrap();
        let c = Config::load_from(&path).unwrap().cursor;
        assert!(c.lock_enabled && !c.shake_enabled);
        assert_eq!(c.shake_sensitivity, 5);
    }

    #[test]
    fn sensitivity_outside_the_range_is_clamped_when_used() {
        let low = CursorConfig {
            shake_sensitivity: 0,
            ..CursorConfig::default()
        };
        let high = CursorConfig {
            shake_sensitivity: 400,
            ..CursorConfig::default()
        };
        assert_eq!((low.sensitivity(), high.sensitivity()), (1, 10));
    }

    #[test]
    fn version_four_file_with_halves_and_quarters_loads_and_the_keys_are_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(
            &path,
            "version = 4\n[hotkeys]\nlock_cursor = \"F8\"\n[switcher]\nenabled = false\nhalves = false\nquarters = false\n[cursor]\nshake_sensitivity = 7\n",
        )
        .unwrap();
        let loaded = Config::load_from(&path).unwrap();
        assert_eq!(loaded.version, CONFIG_VERSION);
        assert!(!loaded.switcher.enabled);
        assert_eq!(loaded.hotkeys.lock_cursor, "F8");
        assert_eq!(loaded.cursor.shake_sensitivity, 7);
        loaded.save_to(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("version = 6"));
        assert!(
            !text.contains("halves") && !text.contains("quarters"),
            "{text}"
        );
        assert_eq!(Config::load_from(&path).unwrap(), loaded);
    }

    #[test]
    fn version_six_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let mut config = Config::default();
        config.switcher.enabled = false;
        config.save_to(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("[switcher]") && text.contains("version = 6"));
        assert_eq!(Config::load_from(&path).unwrap(), config);
    }

    /// A file as v0.1.0 wrote it (layout version 5).
    const V010_FILE: &str = r#"version = 5

[hotkeys]
overlay_toggle = "Ctrl+Alt+Space"
lock_cursor = "Ctrl+Shift+F8"
quick_panel = "Ctrl+Alt+P"

[switcher]
enabled = false

[app_groups]
launch_timeout_secs = 20

[panel]
enabled = true
display = "\\\\.\\DISPLAY2"
screenshot_dir = ""

[cursor]
lock_enabled = true
shake_enabled = false
shake_sensitivity = 7

[[groups]]
id = 1
name = "Code"

[[groups.entries]]
exe_path = "C:\\Apps\\editor.exe"
args = []
show_state = "normal"
dpi = 96

[groups.entries.display]
name = "\\\\.\\DISPLAY1"
index = 0
width = 1920
height = 1080

[groups.entries.rect]
x = 0
y = 0
width = 800
height = 600
"#;

    #[test]
    fn a_v010_file_migrates_to_version_six_and_keeps_every_value() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, V010_FILE).unwrap();
        let loaded = Config::load_from(&path).unwrap();
        assert_eq!(loaded.version, 6);
        assert!(loaded.first_run_seen, "an existing user skips the welcome");
        assert_eq!(loaded.appearance, Appearance::default());
        assert_eq!(loaded.hotkeys.overlay_toggle, "Ctrl+Alt+Space");
        assert_eq!(loaded.hotkeys.lock_cursor, "Ctrl+Shift+F8");
        assert!(!loaded.switcher.enabled);
        assert_eq!(loaded.app_groups.launch_timeout_secs, 20);
        assert_eq!(loaded.panel.display, "\\\\.\\DISPLAY2");
        assert_eq!(loaded.cursor.shake_sensitivity, 7);
        assert_eq!(loaded.groups[0].entries[0].exe_name(), "editor.exe");
        loaded.save_to(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("version = 6") && text.contains("first_run_seen = true"));
        assert!(text.contains("[appearance]") && text.contains("theme = \"system\""));
        assert!(text.contains("overlay_toggle"), "the old key is kept");
        assert_eq!(Config::load_from(&path).unwrap(), loaded);
    }

    #[test]
    fn a_new_install_has_not_seen_the_first_run() {
        let dir = tempfile::tempdir().unwrap();
        let fresh = Config::load_from(&dir.path().join("none.toml")).unwrap();
        assert!(!fresh.first_run_seen);
        // a partial file without a version line is of the current layout
        let path = dir.path().join("config.toml");
        std::fs::write(&path, "[cursor]\nshake_enabled = false\n").unwrap();
        assert!(!Config::load_from(&path).unwrap().first_run_seen);
    }

    #[test]
    fn appearance_round_trips_and_maps_to_theme_preferences() {
        use displaywise_platform::theme::{AccentSource, AppMode};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let config = Config {
            appearance: Appearance {
                theme: ThemeChoice::Dark,
                accent: AccentChoice::Brand,
            },
            first_run_seen: true,
            ..Config::default()
        };
        config.save_to(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("theme = \"dark\"") && text.contains("accent = \"brand\""));
        let loaded = Config::load_from(&path).unwrap();
        assert_eq!(loaded, config);
        let p = loaded.appearance.preferences();
        assert_eq!((p.mode, p.accent), (AppMode::Dark, AccentSource::Brand));
        std::fs::write(&path, "version = 6\n[appearance]\ntheme = \"purple\"\n").unwrap();
        assert!(matches!(
            Config::load_from(&path),
            Err(ConfigError::Parse(_))
        ));
    }

    #[test]
    fn reset_keeps_groups_and_the_first_run_flag() {
        let mut config = Config {
            groups: vec![sample_group(4, "Code")],
            first_run_seen: true,
            ..Config::default()
        };
        config.switcher.enabled = false;
        config.hotkeys.quick_panel = "F9".to_owned();
        config.appearance.theme = ThemeChoice::Light;
        let reset = config.reset_settings();
        assert_eq!(reset.groups, config.groups);
        assert!(reset.first_run_seen && reset.switcher.enabled);
        assert_eq!(reset.hotkeys.quick_panel, "Ctrl+Alt+P");
        assert_eq!(reset.appearance, Appearance::default());
    }
}
