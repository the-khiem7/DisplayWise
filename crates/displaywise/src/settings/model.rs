//! The state logic of the settings window, free of drawing: the pages and
//! their order, the hotkey rows with their conflict and refusal messages,
//! folder text without the user name, launch results in words and the group
//! editor. Every function here is tested without a window.

use crate::config::Config;
use crate::cursor::CursorInfo;
use crate::groups::capture::{capturable, entry_from_window};
use crate::groups::launch::EntryResult;
use crate::groups::runner::RunState;
use crate::groups::{find_display, retarget, Entry, Group, ShowState};
use crate::ui::widgets::{CaptureEvent, HotkeyCapture};
use displaywise_platform::panel_layout::SettingsPage;
use displaywise_platform::{DisplayInfo, WindowInfo};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// A page of the settings window, in navigation order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Page {
    General,
    Switcher,
    Cursor,
    Hotkeys,
    QuickPanel,
    AppGroups,
    About,
}

impl Page {
    /// Every page in navigation order; About sits at the bottom of the pane.
    pub const ALL: [Page; 7] = [
        Page::General,
        Page::Switcher,
        Page::Cursor,
        Page::Hotkeys,
        Page::QuickPanel,
        Page::AppGroups,
        Page::About,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Page::General => "General",
            Page::Switcher => "Window switcher",
            Page::Cursor => "Cursor",
            Page::Hotkeys => "Hotkeys",
            Page::QuickPanel => "Quick panel",
            Page::AppGroups => "App groups",
            Page::About => "About",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Page::General => "general",
            Page::Switcher => "layout",
            Page::Cursor => "cursor-lock",
            Page::Hotkeys => "keyboard",
            Page::QuickPanel => "display",
            Page::AppGroups => "app-group",
            Page::About => "info",
        }
    }

    pub fn index(self) -> usize {
        Page::ALL.iter().position(|p| *p == self).unwrap_or(0)
    }

    /// The page after an arrow key in the navigation: Up and Down move one
    /// page, Home and End jump to the ends; the ends do not wrap.
    pub fn after_key(self, key: egui::Key) -> Page {
        let i = self.index();
        let last = Page::ALL.len() - 1;
        let next = match key {
            egui::Key::ArrowUp => i.saturating_sub(1),
            egui::Key::ArrowDown => (i + 1).min(last),
            egui::Key::Home => 0,
            egui::Key::End => last,
            _ => i,
        };
        Page::ALL[next]
    }
}

use eframe::egui;

impl From<SettingsPage> for Page {
    fn from(p: SettingsPage) -> Self {
        match p {
            SettingsPage::QuickPanel => Page::QuickPanel,
            SettingsPage::AppGroups => Page::AppGroups,
        }
    }
}

/// What the window reads from the rest of the app each frame.
#[derive(Debug, Clone, Default)]
pub struct Env {
    pub version: String,
    /// The start with Windows state; `None` when it could not be read.
    pub autostart: Option<bool>,
    pub displays: Vec<DisplayInfo>,
    pub cursor: CursorInfo,
    /// The quick panel hotkey problem; empty when fine.
    pub panel_hotkey_status: String,
    /// The running or last finished group launch.
    pub run: Option<RunState>,
    /// The settings folder as shown, never with the user name.
    pub config_folder: String,
    /// The screenshot folder as shown, never with the user name.
    pub screenshot_folder: String,
}

/// What the window asks the app to do; the app runs it after the frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// The configuration changed: apply it to the features and save it.
    ConfigChanged,
    /// The person changed the start with Windows switch.
    SetAutostart(bool),
    OpenConfigFolder,
    OpenScreenshotFolder,
    OpenMultitasking,
    OpenUrl(&'static str),
    ToggleLock,
    OpenPanel,
    Launch(u64),
    /// List the open windows and start a new group with them.
    NewGroup,
    /// List the open windows again for the group editor.
    RefreshWindows,
    /// Show the number badge on every display for 3 seconds.
    IdentifyDisplays,
    RetrySave,
    /// A hotkey box started (`true`) or ended (`false`) capture mode. While
    /// it captures, the app's own global hotkeys are unregistered, or Windows
    /// would hand the combination to them instead of to the box.
    PauseHotkeys(bool),
    /// The welcome window was closed; `settings` opens the settings after it.
    FirstRunDone {
        settings: bool,
    },
}

/// The source code address, without the scheme as shown on the About page.
pub const SOURCE_TEXT: &str = "github.com/the-khiem7/DisplayWise";
pub const SOURCE_URL: &str = "https://github.com/the-khiem7/DisplayWise";
pub const RELEASES_URL: &str = "https://github.com/the-khiem7/DisplayWise/releases";
pub const LICENCE_URL: &str = "https://www.gnu.org/licenses/agpl-3.0.html";
pub const LICENCE_NAME: &str = "GNU Affero General Public License v3.0";

// ---------------------------------------------------------------------------
// Folder text

/// A folder as shown in the window: a known root is replaced by its name
/// (`%APPDATA%`, `Pictures`, `%USERPROFILE%`), so the user name never shows.
/// Other folders keep the drive and the last folder name.
pub fn friendly_path(path: &Path, roots: &[(PathBuf, &str)]) -> String {
    for (root, name) in roots {
        if let Ok(rest) = path.strip_prefix(root) {
            let rest = rest.to_string_lossy();
            return if rest.is_empty() {
                (*name).to_owned()
            } else {
                format!("{name}\\{rest}")
            };
        }
    }
    let parts: Vec<String> = path
        .components()
        .map(|c| {
            c.as_os_str()
                .to_string_lossy()
                .trim_end_matches('\\')
                .to_owned()
        })
        .filter(|s| !s.is_empty())
        .collect();
    match parts.len() {
        0 => String::new(),
        1..=2 => parts.join("\\"),
        n => format!("{}\\…\\{}", parts[0], parts[n - 1]),
    }
}

/// The roots of this machine for [`friendly_path`], most specific first.
pub fn known_roots() -> Vec<(PathBuf, &'static str)> {
    let mut roots = Vec::new();
    if let Some(d) = dirs::config_dir() {
        roots.push((d, "%APPDATA%"));
    }
    if let Some(d) = dirs::picture_dir() {
        roots.push((d, "Pictures"));
    }
    if let Some(d) = dirs::home_dir() {
        roots.push((d, "%USERPROFILE%"));
    }
    roots
}

/// The screenshot folder setting as shown; empty is the default folder.
pub fn screenshot_text(setting: &str, roots: &[(PathBuf, &str)]) -> String {
    if setting.trim().is_empty() {
        "Pictures\\DisplayWise".to_owned()
    } else {
        friendly_path(Path::new(setting.trim()), roots)
    }
}

// ---------------------------------------------------------------------------
// Displays

/// The number of a display by device name, the one its drag panel badge
/// shows (`displaywise_platform::display_numbers`).
pub fn display_number(displays: &[DisplayInfo], name: &str) -> Option<u32> {
    displaywise_platform::display_number_of(displays, name)
}

/// The number of each display, by list position; see [`display_number`].
pub fn display_numbers(displays: &[DisplayInfo]) -> Vec<u32> {
    displaywise_platform::display_numbers(displays)
}

/// The device name without its `\\.\` prefix, for a display that is gone.
pub fn short_device(name: &str) -> &str {
    name.trim_start_matches("\\\\.\\")
}

/// Which display box of the quick panel page is selected: the saved display,
/// else the primary one when the setting is empty. `None` while a saved
/// display is not connected.
pub fn dock_selected(displays: &[DisplayInfo], setting: &str) -> Option<usize> {
    if setting.is_empty() {
        displays.iter().position(|d| d.primary)
    } else {
        displays.iter().position(|d| d.name == setting)
    }
}

/// The cursor lock state in words.
pub fn lock_text(info: &CursorInfo, displays: &[DisplayInfo]) -> String {
    match &info.locked_display {
        Some(name) => match display_number(displays, name) {
            Some(n) => format!("Cursor locked to display {n}"),
            None => format!("Cursor locked to {}", short_device(name)),
        },
        None => "Cursor is free".to_owned(),
    }
}

// ---------------------------------------------------------------------------
// Hotkeys

/// A feature with a hotkey on the Hotkeys page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Feature {
    QuickPanel,
    LockCursor,
}

impl Feature {
    pub const ALL: [Feature; 2] = [Feature::QuickPanel, Feature::LockCursor];

    /// The name a conflict message uses.
    pub fn name(self) -> &'static str {
        match self {
            Feature::QuickPanel => "Quick panel",
            Feature::LockCursor => "Lock cursor",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Feature::QuickPanel => "Open the quick panel",
            Feature::LockCursor => "Lock cursor",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Feature::QuickPanel => "Opens and closes the quick panel.",
            Feature::LockCursor => "Locks the cursor to its display, or releases it.",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Feature::QuickPanel => "display",
            Feature::LockCursor => "cursor-lock",
        }
    }

    pub fn value(self, config: &Config) -> &str {
        match self {
            Feature::QuickPanel => &config.hotkeys.quick_panel,
            Feature::LockCursor => &config.hotkeys.lock_cursor,
        }
    }

    fn slot(self, config: &mut Config) -> &mut String {
        match self {
            Feature::QuickPanel => &mut config.hotkeys.quick_panel,
            Feature::LockCursor => &mut config.hotkeys.lock_cursor,
        }
    }

    /// The other features' hotkeys with their names. The leftover overlay
    /// hotkey is never one of them.
    pub fn others(self, config: &Config) -> Vec<(&'static str, String)> {
        Feature::ALL
            .into_iter()
            .filter(|f| *f != self)
            .map(|f| (f.name(), f.value(config).to_owned()))
            .filter(|(_, v)| !v.is_empty())
            .collect()
    }

    /// The problem the feature reported for its saved hotkey.
    pub fn status(self, env: &Env) -> &str {
        match self {
            Feature::QuickPanel => &env.panel_hotkey_status,
            Feature::LockCursor => &env.cursor.hotkey_status,
        }
    }

    /// True when the feature is turned on, so its hotkey is registered.
    pub fn enabled(self, config: &Config) -> bool {
        match self {
            Feature::QuickPanel => config.panel.enabled,
            Feature::LockCursor => config.cursor.lock_enabled,
        }
    }
}

/// The message of a hotkey Windows did not register: the saved combination
/// and the likely reason, in words.
pub fn refused_message(value: &str, status: &str) -> Option<String> {
    if status.trim().is_empty() || value.trim().is_empty() {
        return None;
    }
    if status.contains("taken by another program") {
        Some(format!(
            "Windows did not accept {value}. Another app may use it."
        ))
    } else {
        let s = status.trim();
        let mut c = s.chars();
        Some(match c.next() {
            Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
            None => String::new(),
        })
    }
}

/// The hotkey rows: one capture control per feature.
#[derive(Debug, Clone)]
pub struct HotkeyRows {
    pub captures: [HotkeyCapture; 2],
}

impl HotkeyRows {
    pub fn new(config: &Config) -> Self {
        Self {
            captures: Feature::ALL.map(|f| HotkeyCapture::new(f.value(config))),
        }
    }

    pub fn capture(&mut self, f: Feature) -> &mut HotkeyCapture {
        &mut self.captures[f as usize]
    }

    /// The error line of a row: the capture's own message (a conflict names
    /// the feature), else Windows refusing the saved combination. A feature
    /// that is turned off registers nothing, so it reports nothing.
    pub fn error(&self, f: Feature, config: &Config, env: &Env) -> Option<String> {
        let c = &self.captures[f as usize];
        if let Some(e) = &c.error {
            return Some(e.clone());
        }
        if c.capturing || !f.enabled(config) {
            return None;
        }
        refused_message(f.value(config), f.status(env))
    }

    /// True when a row shows an error; the navigation shows a warning dot.
    pub fn any_problem(&self, config: &Config, env: &Env) -> bool {
        Feature::ALL
            .into_iter()
            .any(|f| self.error(f, config, env).is_some())
    }

    /// Applies what a key did in a capture control; true when the
    /// configuration changed.
    pub fn apply(&mut self, f: Feature, event: &CaptureEvent, config: &mut Config) -> bool {
        match event {
            CaptureEvent::Changed(v) => {
                *f.slot(config) = v.clone();
                true
            }
            CaptureEvent::Cleared => {
                f.slot(config).clear();
                true
            }
            _ => false,
        }
    }

    /// Puts both hotkeys back to their defaults.
    pub fn restore_defaults(&mut self, config: &mut Config) -> bool {
        let d = crate::config::Hotkeys::default();
        let before = (
            config.hotkeys.quick_panel.clone(),
            config.hotkeys.lock_cursor.clone(),
        );
        config.hotkeys.quick_panel = d.quick_panel;
        config.hotkeys.lock_cursor = d.lock_cursor;
        *self = Self::new(config);
        before
            != (
                config.hotkeys.quick_panel.clone(),
                config.hotkeys.lock_cursor.clone(),
            )
    }

    /// Takes the saved values after the configuration changed elsewhere.
    pub fn sync(&mut self, config: &Config) {
        for f in Feature::ALL {
            let c = &mut self.captures[f as usize];
            if !c.capturing && c.error.is_none() && c.value != f.value(config) {
                c.value = f.value(config).to_owned();
            }
        }
    }
}

// ---------------------------------------------------------------------------
// App groups

/// The wait times offered, in seconds; the saved value is added when it is
/// not one of them.
pub fn wait_choices(current: u32) -> Vec<u32> {
    let mut v = vec![5, 10, 15, 20, 30, 45, 60, 90, 120];
    if !v.contains(&current) {
        v.push(current);
        v.sort_unstable();
    }
    v
}

/// The number of placed windows and of entries.
pub fn placed_count(run: &RunState) -> (usize, usize) {
    let placed = run
        .results
        .iter()
        .filter(|r| r.as_ref().is_some_and(EntryResult::is_placed))
        .count();
    (placed, run.results.len())
}

/// The heading of the result list inside a group card.
pub fn launch_summary(run: &RunState) -> String {
    let (placed, total) = placed_count(run);
    if run.done {
        format!("Last launch: {placed} of {total} placed")
    } else {
        format!("Launching: {placed} of {total} placed")
    }
}

/// The result of one entry in a few words; true when it is a problem.
pub fn result_text(result: Option<&EntryResult>) -> (&'static str, bool) {
    match result {
        None => ("Waiting for the window", false),
        Some(EntryResult::Placed) => ("Placed", false),
        Some(EntryResult::DisplayMissing) => ("Placed on the primary display", false),
        Some(EntryResult::TimedOut) => ("Timed out", true),
        Some(EntryResult::LaunchFailed(_)) => ("Could not start", true),
        Some(EntryResult::PlaceFailed(_)) => ("Could not place", true),
    }
}

/// `1 app`, `3 apps`.
pub fn apps_text(n: usize) -> String {
    if n == 1 {
        "1 app".to_owned()
    } else {
        format!("{n} apps")
    }
}

/// How an entry is placed, in words.
pub fn placement_text(entry: &Entry) -> &'static str {
    match entry.show_state {
        ShowState::Maximized => "Maximized",
        ShowState::Normal => "Same size and place",
    }
}

/// Whether the editor makes a group or changes one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorMode {
    New,
    Edit(u64),
}

/// True when a text holds a file path: a drive (`C:\`, `C:/`) or a network
/// path (`\\server`).
pub fn has_path(text: &str) -> bool {
    let b = text.as_bytes();
    text.contains("\\\\")
        || b.windows(3)
            .any(|w| w[0].is_ascii_alphabetic() && w[1] == b':' && (w[2] == b'\\' || w[2] == b'/'))
}

/// The program name of a window: its file name without `.exe`.
pub fn program_name(w: &WindowInfo) -> String {
    let name = w
        .exe_path
        .as_ref()
        .and_then(|p| p.file_stem())
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    if name.is_empty() || has_path(&name) {
        "Program".to_owned()
    } else {
        name
    }
}

/// How the group editor names a window: its title, or the program name when
/// the title holds a path (a console window shows the full path of its
/// program, with the user name, as its title).
pub fn window_label(w: &WindowInfo) -> String {
    if w.title.trim().is_empty() || has_path(&w.title) {
        program_name(w)
    } else {
        w.title.clone()
    }
}

/// The group editor dialog: a name, the open windows to pick from (new
/// groups only) and the entries with their display.
#[derive(Debug, Clone)]
pub struct GroupEditor {
    pub mode: EditorMode,
    pub name: String,
    /// True after the name was edited or a save was tried, so an empty name
    /// is reported only then.
    pub name_touched: bool,
    /// Open windows that can be saved, with their check mark.
    pub windows: Vec<(WindowInfo, bool)>,
    /// Open windows left out because their program cannot be read.
    pub hidden: usize,
    /// The entries of a group being edited.
    pub entries: Vec<Entry>,
    /// The display chosen per picked window, by window id.
    pub targets: HashMap<isize, usize>,
}

impl GroupEditor {
    /// A new group from the open windows, every window unchecked.
    pub fn new_group(all: Vec<WindowInfo>) -> Self {
        let total = all.len();
        let windows = capturable(all);
        Self {
            mode: EditorMode::New,
            name: String::new(),
            name_touched: false,
            hidden: total - windows.len(),
            windows: windows.into_iter().map(|w| (w, false)).collect(),
            entries: Vec::new(),
            targets: HashMap::new(),
        }
    }

    /// Changes an existing group: its name and entries.
    pub fn edit(group: &Group) -> Self {
        Self {
            mode: EditorMode::Edit(group.id),
            name: group.name.clone(),
            name_touched: false,
            windows: Vec::new(),
            hidden: 0,
            entries: group.entries.clone(),
            targets: HashMap::new(),
        }
    }

    /// Takes a new list of open windows; windows still open keep their
    /// check mark and display.
    pub fn refresh(&mut self, all: Vec<WindowInfo>) {
        let total = all.len();
        let windows = capturable(all);
        self.hidden = total - windows.len();
        let checked: Vec<isize> = self
            .windows
            .iter()
            .filter(|(_, on)| *on)
            .map(|(w, _)| w.id)
            .collect();
        self.windows = windows
            .into_iter()
            .map(|w| {
                let on = checked.contains(&w.id);
                (w, on)
            })
            .collect();
        let ids: Vec<isize> = self.windows.iter().map(|(w, _)| w.id).collect();
        self.targets.retain(|id, _| ids.contains(id));
    }

    pub fn title(&self) -> &'static str {
        match self.mode {
            EditorMode::New => "New group",
            EditorMode::Edit(_) => "Edit group",
        }
    }

    /// The entries the group would get: the checked windows of a new group
    /// (with the display chosen for them) or the edited entries.
    pub fn result_entries(&self, displays: &[DisplayInfo]) -> Vec<Entry> {
        match self.mode {
            EditorMode::Edit(_) => self.entries.clone(),
            EditorMode::New => self
                .windows
                .iter()
                .filter(|(_, on)| *on)
                .filter_map(|(w, _)| {
                    let mut e = entry_from_window(w, displays)?;
                    if let Some(&d) = self.targets.get(&w.id) {
                        if let Some(info) = displays.get(d) {
                            retarget(&mut e, d, info);
                        }
                    }
                    Some(e)
                })
                .collect(),
        }
    }

    /// Moves entry `index` of the result list to display `d`.
    pub fn set_display(&mut self, index: usize, d: usize, displays: &[DisplayInfo]) {
        match self.mode {
            EditorMode::Edit(_) => {
                if let (Some(e), Some(info)) = (self.entries.get_mut(index), displays.get(d)) {
                    retarget(e, d, info);
                }
            }
            EditorMode::New => {
                if let Some(id) = self.checked_ids().get(index) {
                    self.targets.insert(*id, d);
                }
            }
        }
    }

    /// Removes entry `index` of the result list (unchecks its window).
    pub fn remove(&mut self, index: usize) {
        match self.mode {
            EditorMode::Edit(_) => {
                if index < self.entries.len() {
                    self.entries.remove(index);
                }
            }
            EditorMode::New => {
                if let Some(id) = self.checked_ids().get(index).copied() {
                    if let Some(w) = self.windows.iter_mut().find(|(w, _)| w.id == id) {
                        w.1 = false;
                    }
                }
            }
        }
    }

    fn checked_ids(&self) -> Vec<isize> {
        self.windows
            .iter()
            .filter(|(_, on)| *on)
            .map(|(w, _)| w.id)
            .collect()
    }

    /// The name problem, if any: empty, or used by another group.
    pub fn name_error(&self, groups: &[Group]) -> Option<&'static str> {
        let name = self.name.trim();
        let own = match self.mode {
            EditorMode::Edit(id) => Some(id),
            EditorMode::New => None,
        };
        if name.is_empty() {
            return Some("Enter a name for the group.");
        }
        if groups
            .iter()
            .any(|g| Some(g.id) != own && g.name.trim().eq_ignore_ascii_case(name))
        {
            return Some("Another group has this name.");
        }
        None
    }

    /// True when the primary button may save.
    pub fn can_save(&self, groups: &[Group], displays: &[DisplayInfo]) -> bool {
        self.name_error(groups).is_none() && !self.result_entries(displays).is_empty()
    }

    /// The primary button text.
    pub fn primary_label(&self, displays: &[DisplayInfo]) -> String {
        match self.mode {
            EditorMode::New => format!("Create group ({})", self.result_entries(displays).len()),
            EditorMode::Edit(_) => "Save".to_owned(),
        }
    }

    /// Saves into the groups; `None` (and the name marked touched) when the
    /// form is not complete. Returns the group id.
    pub fn save(&mut self, groups: &mut Vec<Group>, displays: &[DisplayInfo]) -> Option<u64> {
        self.name_touched = true;
        if !self.can_save(groups, displays) {
            return None;
        }
        let entries = self.result_entries(displays);
        let name = self.name.trim().to_owned();
        match self.mode {
            EditorMode::New => Some(crate::groups::add_group(groups, &name, entries)),
            EditorMode::Edit(id) => {
                if !crate::groups::rename_group(groups, id, &name) {
                    return None;
                }
                let g = groups.iter_mut().find(|g| g.id == id)?;
                g.entries = entries;
                Some(id)
            }
        }
    }
}

/// The display an entry is on, as the index in the connected displays.
pub fn entry_display(entry: &Entry, displays: &[DisplayInfo]) -> Option<usize> {
    find_display(displays, &entry.display)
}

#[cfg(test)]
mod tests {
    use super::*;
    use displaywise_platform::geometry::PxRect;

    fn display(name: &str, x: i32, primary: bool) -> DisplayInfo {
        DisplayInfo {
            name: name.to_owned(),
            x,
            y: 0,
            width: 1920,
            height: 1080,
            primary,
            work: PxRect::from_size(x, 0, 1920, 1040),
            dpi: 96,
        }
    }

    fn displays() -> Vec<DisplayInfo> {
        vec![
            display("\\\\.\\DISPLAY1", 0, true),
            display("\\\\.\\DISPLAY2", 1920, false),
        ]
    }

    fn window(id: isize, title: &str, exe: Option<&str>, x: i32) -> WindowInfo {
        WindowInfo {
            id,
            pid: id as u32,
            title: title.to_owned(),
            exe_path: exe.map(PathBuf::from),
            args: Some(Vec::new()),
            frame: PxRect::from_size(x + 10, 10, 800, 600),
            maximized: false,
        }
    }

    #[test]
    fn a_refresh_keeps_the_checks_of_windows_still_open() {
        let mut ed = GroupEditor::new_group(Vec::new());
        assert!(ed.windows.is_empty(), "the empty state shows");
        ed.name = "Daily".into();
        ed.refresh(vec![
            window(1, "A", Some("C:\\a.exe"), 0),
            window(2, "B", Some("C:\\b.exe"), 0),
            window(3, "C", None, 0),
        ]);
        assert_eq!((ed.windows.len(), ed.hidden), (2, 1));
        ed.windows[1].1 = true;
        ed.targets.insert(2, 1);
        ed.targets.insert(1, 0);
        ed.refresh(vec![
            window(2, "B", Some("C:\\b.exe"), 0),
            window(4, "D", Some("C:\\d.exe"), 0),
        ]);
        let ids: Vec<(isize, bool)> = ed.windows.iter().map(|(w, on)| (w.id, *on)).collect();
        assert_eq!(ids, [(2, true), (4, false)]);
        assert_eq!(ed.targets.get(&2), Some(&1));
        assert!(!ed.targets.contains_key(&1), "a closed window is forgotten");
        assert_eq!((ed.name.as_str(), ed.hidden), ("Daily", 0));
    }

    #[test]
    fn pages_keep_their_order_and_arrow_keys_move_without_wrapping() {
        assert_eq!(Page::ALL[0], Page::General);
        assert_eq!(Page::ALL[6], Page::About);
        assert_eq!(Page::General.after_key(egui::Key::ArrowUp), Page::General);
        assert_eq!(
            Page::General.after_key(egui::Key::ArrowDown),
            Page::Switcher
        );
        assert_eq!(Page::AppGroups.after_key(egui::Key::ArrowDown), Page::About);
        assert_eq!(Page::About.after_key(egui::Key::ArrowDown), Page::About);
        assert_eq!(Page::Cursor.after_key(egui::Key::End), Page::About);
        assert_eq!(Page::Cursor.after_key(egui::Key::Home), Page::General);
        assert_eq!(Page::from(SettingsPage::QuickPanel), Page::QuickPanel);
        assert_eq!(Page::from(SettingsPage::AppGroups), Page::AppGroups);
        let titles: Vec<_> = Page::ALL.iter().map(|p| p.title()).collect();
        assert_eq!(
            titles,
            [
                "General",
                "Window switcher",
                "Cursor",
                "Hotkeys",
                "Quick panel",
                "App groups",
                "About"
            ]
        );
    }

    #[test]
    fn folders_never_show_the_user_name() {
        let roots = vec![
            (
                PathBuf::from("C:\\Users\\someone\\AppData\\Roaming"),
                "%APPDATA%",
            ),
            (PathBuf::from("C:\\Users\\someone\\Pictures"), "Pictures"),
            (PathBuf::from("C:\\Users\\someone"), "%USERPROFILE%"),
        ];
        let f = |p: &str| friendly_path(Path::new(p), &roots);
        assert_eq!(
            f("C:\\Users\\someone\\AppData\\Roaming\\DisplayWise"),
            "%APPDATA%\\DisplayWise"
        );
        assert_eq!(f("C:\\Users\\someone\\Pictures\\Shots"), "Pictures\\Shots");
        assert_eq!(f("C:\\Users\\someone\\Desktop"), "%USERPROFILE%\\Desktop");
        assert_eq!(f("D:\\Shots"), "D:\\Shots");
        assert_eq!(f("D:\\Work\\Deep\\Shots"), "D:\\…\\Shots");
        for p in [
            "C:\\Users\\someone\\AppData\\Roaming\\DisplayWise",
            "C:\\Users\\someone\\x\\y",
        ] {
            assert!(!f(p).contains("someone"), "{}", f(p));
        }
        assert_eq!(screenshot_text("", &roots), "Pictures\\DisplayWise");
        assert_eq!(
            screenshot_text("C:\\Users\\someone\\Pictures\\Shots", &roots),
            "Pictures\\Shots"
        );
    }

    #[test]
    fn display_numbers_lock_text_and_the_docked_box() {
        let d = displays();
        assert_eq!(display_number(&d, "\\\\.\\DISPLAY2"), Some(2));
        let mut info = CursorInfo::default();
        assert_eq!(lock_text(&info, &d), "Cursor is free");
        info.locked_display = Some("\\\\.\\DISPLAY1".to_owned());
        assert_eq!(lock_text(&info, &d), "Cursor locked to display 1");
        info.locked_display = Some("\\\\.\\DISPLAY9".to_owned());
        assert_eq!(lock_text(&info, &d), "Cursor locked to DISPLAY9");
        assert_eq!(dock_selected(&d, ""), Some(0));
        assert_eq!(dock_selected(&d, "\\\\.\\DISPLAY2"), Some(1));
        assert_eq!(dock_selected(&d, "\\\\.\\DISPLAY3"), None);
    }

    fn ctrl_alt() -> crate::ui::widgets::Mods {
        crate::ui::widgets::Mods {
            ctrl: true,
            alt: true,
            ..Default::default()
        }
    }

    #[test]
    fn a_hotkey_conflict_names_the_feature_and_saves_nothing() {
        let mut config = Config::default();
        let env = Env::default();
        let mut rows = HotkeyRows::new(&config);
        let others = Feature::QuickPanel.others(&config);
        let others: Vec<(&str, &str)> = others.iter().map(|(n, v)| (*n, v.as_str())).collect();
        assert_eq!(others, [("Lock cursor", "Ctrl+Alt+L")], "no overlay hotkey");
        let cap = rows.capture(Feature::QuickPanel);
        cap.start();
        let e = cap.key("L", ctrl_alt(), &others);
        assert_eq!(e, CaptureEvent::Rejected);
        assert!(!rows.apply(Feature::QuickPanel, &e, &mut config));
        assert_eq!(config.hotkeys.quick_panel, "Ctrl+Alt+P");
        assert_eq!(
            rows.error(Feature::QuickPanel, &config, &env).as_deref(),
            Some("Ctrl+Alt+L is already used by Lock cursor")
        );
        assert!(rows.any_problem(&config, &env));
        // the leftover overlay combination is free to use
        let e = rows
            .capture(Feature::QuickPanel)
            .key("Space", ctrl_alt(), &others);
        assert_eq!(e, CaptureEvent::Changed("Ctrl+Alt+Space".into()));
        assert!(rows.apply(Feature::QuickPanel, &e, &mut config));
        assert_eq!(config.hotkeys.quick_panel, "Ctrl+Alt+Space");
        assert!(!rows.any_problem(&config, &env));
    }

    #[test]
    fn modifiers_are_ctrl_alt_and_shift_and_a_key_alone_is_refused() {
        let mut rows = HotkeyRows::new(&Config::default());
        let cap = rows.capture(Feature::LockCursor);
        cap.start();
        assert_eq!(
            cap.key("K", Default::default(), &[]),
            CaptureEvent::Rejected
        );
        assert!(cap
            .error
            .as_deref()
            .unwrap()
            .contains("needs Ctrl, Alt, Shift"));
        let shift = crate::ui::widgets::Mods {
            shift: true,
            ..Default::default()
        };
        assert_eq!(
            cap.key("F8", shift, &[]),
            CaptureEvent::Changed("Shift+F8".into())
        );
    }

    #[test]
    fn a_refused_hotkey_shows_on_its_row_until_it_is_turned_off() {
        let mut config = Config::default();
        config.hotkeys.lock_cursor = "Ctrl+Shift+K".to_owned();
        let mut env = Env::default();
        env.cursor.hotkey_status =
            "Ctrl+Shift+K is taken by another program (code 1409)".to_owned();
        let rows = HotkeyRows::new(&config);
        assert_eq!(
            rows.error(Feature::LockCursor, &config, &env).as_deref(),
            Some("Windows did not accept Ctrl+Shift+K. Another app may use it.")
        );
        assert!(rows.error(Feature::QuickPanel, &config, &env).is_none());
        config.cursor.lock_enabled = false;
        assert!(!rows.any_problem(&config, &env));
        assert_eq!(refused_message("", "x"), None);
        assert_eq!(
            refused_message("F9", "lock hotkey not set: x").as_deref(),
            Some("Lock hotkey not set: x")
        );
    }

    #[test]
    fn backspace_clears_and_restore_puts_the_defaults_back() {
        let mut config = Config::default();
        let mut rows = HotkeyRows::new(&config);
        rows.capture(Feature::QuickPanel).start();
        let e = rows
            .capture(Feature::QuickPanel)
            .key("Backspace", Default::default(), &[]);
        assert_eq!(e, CaptureEvent::Cleared);
        assert!(rows.apply(Feature::QuickPanel, &e, &mut config));
        assert!(config.hotkeys.quick_panel.is_empty());
        let env = Env {
            panel_hotkey_status: "anything".into(),
            ..Env::default()
        };
        assert!(
            !rows.any_problem(&config, &env),
            "a cleared hotkey is no problem"
        );
        assert!(rows.restore_defaults(&mut config));
        assert_eq!(config.hotkeys.quick_panel, "Ctrl+Alt+P");
        assert!(!rows.restore_defaults(&mut config));
    }

    #[test]
    fn launch_results_read_as_words() {
        let run = RunState {
            group_id: 1,
            group_name: "Code".into(),
            entry_names: vec!["a.exe".into(), "b.exe".into(), "c.exe".into()],
            results: vec![
                Some(EntryResult::Placed),
                Some(EntryResult::TimedOut),
                Some(EntryResult::DisplayMissing),
            ],
            done: true,
        };
        assert_eq!(launch_summary(&run), "Last launch: 2 of 3 placed");
        assert_eq!(result_text(run.results[1].as_ref()), ("Timed out", true));
        assert_eq!(result_text(None), ("Waiting for the window", false));
        assert_eq!(
            result_text(Some(&EntryResult::LaunchFailed("C:\\x".into()))).0,
            "Could not start",
            "no path in the words"
        );
        assert_eq!(apps_text(1), "1 app");
        assert_eq!(wait_choices(15), [5, 10, 15, 20, 30, 45, 60, 90, 120]);
        assert!(wait_choices(17).contains(&17));
    }

    #[test]
    fn the_new_group_editor_picks_windows_validates_and_creates() {
        let d = displays();
        let all = vec![
            window(1, "Notes - Editor", Some("C:\\Apps\\editor.exe"), 0),
            window(2, "Build - Terminal", Some("C:\\Apps\\terminal.exe"), 1920),
            window(3, "Locked", None, 0),
        ];
        let mut ed = GroupEditor::new_group(all);
        assert_eq!((ed.windows.len(), ed.hidden), (2, 1));
        let mut groups = vec![Group {
            id: 4,
            name: "Code".into(),
            entries: Vec::new(),
        }];
        assert!(!ed.can_save(&groups, &d));
        assert_eq!(ed.primary_label(&d), "Create group (0)");
        assert_eq!(ed.save(&mut groups, &d), None);
        assert!(ed.name_touched);
        assert_eq!(ed.name_error(&groups), Some("Enter a name for the group."));
        ed.name = " code ".into();
        assert_eq!(ed.name_error(&groups), Some("Another group has this name."));
        ed.name = "Writing".into();
        ed.windows[0].1 = true;
        ed.windows[1].1 = true;
        assert_eq!(ed.primary_label(&d), "Create group (2)");
        ed.set_display(1, 0, &d);
        let entries = ed.result_entries(&d);
        assert_eq!(entries[1].display.name, "\\\\.\\DISPLAY1");
        ed.remove(0);
        assert_eq!(ed.result_entries(&d).len(), 1);
        let id = ed.save(&mut groups, &d).unwrap();
        let g = groups.iter().find(|g| g.id == id).unwrap();
        assert_eq!((g.name.as_str(), g.entries.len()), ("Writing", 1));
        assert_eq!(g.entries[0].exe_name(), "terminal.exe");
    }

    #[test]
    fn the_edit_editor_renames_retargets_and_removes() {
        let d = displays();
        let entry =
            entry_from_window(&window(1, "Notes", Some("C:\\Apps\\notes.exe"), 0), &d).unwrap();
        let mut groups = vec![Group {
            id: 2,
            name: "Code".into(),
            entries: vec![entry.clone(), entry],
        }];
        let mut ed = GroupEditor::edit(&groups[0]);
        assert_eq!(
            (ed.title(), ed.primary_label(&d)),
            ("Edit group", "Save".into())
        );
        assert_eq!(ed.name_error(&groups), None, "its own name is fine");
        ed.set_display(0, 1, &d);
        assert_eq!(entry_display(&ed.entries[0], &d), Some(1));
        ed.remove(1);
        ed.name = "Daily".into();
        assert_eq!(ed.save(&mut groups, &d), Some(2));
        assert_eq!(groups[0].name, "Daily");
        assert_eq!(groups[0].entries.len(), 1);
        ed.remove(0);
        assert!(!ed.can_save(&groups, &d), "a group needs one app");
    }
}
