//! What the quick panel shows and what its buttons do. Pure logic over the
//! platform trait; no window code, so it is tested with a fake platform.

use crate::groups::runner::RunState;
use displaywise_platform::geometry::PxRect;
use displaywise_platform::panel_layout::{
    GroupRow, ItemState, PanelItem, PanelView, SettingsPage, StatusKind, TileView,
};
use displaywise_platform::switcher_panel::display_number;
use displaywise_platform::{DisplayInfo, Platform, PlatformError, ProjectionMode};
use std::path::PathBuf;

/// Most groups listed on the panel; the rest are reached from the settings.
pub const MAX_GROUPS: usize = 6;

/// State of the default microphone as the panel knows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MicState {
    /// Not read yet.
    Unknown,
    Live,
    Muted,
    /// No capture device is set up.
    NoDevice,
    /// Reading or changing the state failed.
    Failed(String),
}

impl MicState {
    fn from_read(result: Result<bool, PlatformError>) -> MicState {
        match result {
            Ok(true) => MicState::Muted,
            Ok(false) => MicState::Live,
            Err(PlatformError::NoDevice) => MicState::NoDevice,
            Err(e) => MicState::Failed(e.to_string()),
        }
    }

    /// The microphone tile: state, icon and caption.
    fn tile(&self) -> (ItemState, &'static str, &'static str) {
        match self {
            MicState::Unknown => (ItemState::Normal, "mic", ""),
            MicState::Live => (ItemState::Active, "mic-filled", "On"),
            MicState::Muted => (ItemState::Normal, "mic-off", "Muted"),
            MicState::NoDevice => (ItemState::Unavailable, "mic-off", "No microphone"),
            MicState::Failed(_) => (ItemState::Normal, "mic", "Error"),
        }
    }
}

/// State of the screen recording button. The recording itself runs in the
/// operating system tool; the panel cannot see or stop it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecorderState {
    Idle,
    /// The tool was opened from the panel.
    Opened,
}

impl RecorderState {
    /// The state after pressing the button; `opened` tells whether the tool opened.
    pub fn after_press(self, opened: bool) -> RecorderState {
        if opened {
            RecorderState::Opened
        } else {
            self
        }
    }

    /// Every time the panel opens the state starts again, because the tool
    /// may have been closed since.
    pub fn on_panel_opened(self) -> RecorderState {
        RecorderState::Idle
    }
}

/// A line for the status area.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Message {
    pub text: String,
    pub error: bool,
    /// Something is still running (a group launch).
    pub busy: bool,
}

impl Message {
    fn info(text: impl Into<String>) -> Message {
        Message {
            text: text.into(),
            ..Message::default()
        }
    }

    fn error(text: impl Into<String>) -> Message {
        Message {
            text: text.into(),
            error: true,
            busy: false,
        }
    }

    fn busy(text: impl Into<String>) -> Message {
        Message {
            text: text.into(),
            error: false,
            busy: true,
        }
    }
}

/// What the cursor lock button shows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum CursorView {
    /// The lock is turned off in the settings or not available.
    Disabled,
    /// The cursor is free.
    #[default]
    Off,
    /// The cursor is held on this display.
    On(String),
}

impl CursorView {
    /// The cursor lock tile: state, icon and caption.
    fn tile(&self) -> (ItemState, &'static str, String) {
        match self {
            CursorView::Disabled => (ItemState::Unavailable, "cursor-lock", "Turned off".into()),
            CursorView::Off => (ItemState::Normal, "cursor-lock", "Off".into()),
            CursorView::On(name) => (ItemState::Active, "cursor-lock-filled", display_label(name)),
        }
    }
}

/// A display as people name it: `Display 2` for the device `\\.\DISPLAY2`,
/// else the name as it is.
fn display_label(device: &str) -> String {
    display_number(device).map_or_else(|| device.to_owned(), |n| format!("Display {n}"))
}

/// What the controller has to do after a press that needs the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// Nothing more; the model already acted.
    None,
    /// Hide the panel, capture the display, then call
    /// [`Model::screenshot_done`].
    Screenshot,
    /// Start the app group with this id.
    LaunchGroup(u64),
    /// Lock the display under the cursor, or release the lock.
    ToggleCursorLock,
    /// Close the panel and open the settings window at a page.
    OpenSettings(SettingsPage),
}

/// The state behind the panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Model {
    pub mic: MicState,
    pub recorder: RecorderState,
    pub message: Message,
    pub cursor: CursorView,
    /// The display mode in use, from the read-only query; `None` when the
    /// query failed.
    pub mode: Option<ProjectionMode>,
    /// How many displays are connected, read when the panel opens; 0 when
    /// unknown.
    pub displays: usize,
    /// The group the panel started that is still starting, with its
    /// progress caption.
    pub launching: Option<(u64, String)>,
}

impl Default for Model {
    fn default() -> Self {
        Self::new()
    }
}

impl Model {
    pub fn new() -> Model {
        Model {
            mic: MicState::Unknown,
            recorder: RecorderState::Idle,
            message: Message::default(),
            cursor: CursorView::default(),
            mode: None,
            displays: 0,
            launching: None,
        }
    }

    /// Reads the display mode in use (a query only).
    pub fn refresh_mode(&mut self, platform: &dyn Platform) {
        self.mode = platform.projection_mode().ok();
    }

    /// Takes the state of the cursor lock and says what changed.
    pub fn set_cursor(&mut self, shown: CursorView) {
        self.message = match (&self.cursor, &shown) {
            (_, CursorView::On(name)) => {
                Message::info(format!("Cursor locked to {}", display_label(name)))
            }
            (CursorView::On(_), CursorView::Off) => Message::info("Cursor released"),
            (_, CursorView::Disabled) => Message::info("Cursor lock is turned off"),
            _ => self.message.clone(),
        };
        self.cursor = shown;
    }

    /// Reads the microphone state.
    pub fn refresh_mic(&mut self, platform: &dyn Platform) {
        self.mic = MicState::from_read(platform.mic_muted());
    }

    /// Called when the panel opens.
    pub fn on_panel_opened(&mut self, platform: &dyn Platform) {
        self.recorder = self.recorder.on_panel_opened();
        self.message = Message::default();
        self.launching = None;
        self.refresh_mic(platform);
        self.refresh_mode(platform);
    }

    /// Handles a press. Simple actions run here; the others are returned
    /// as an [`Effect`] for the controller.
    pub fn press(&mut self, item: PanelItem, platform: &dyn Platform) -> Effect {
        match item {
            PanelItem::ShowDesktop => {
                self.message = match platform.toggle_show_desktop() {
                    Ok(()) => Message::info("Desktop toggled"),
                    Err(e) => Message::error(format!("Show desktop failed: {e}")),
                };
                Effect::None
            }
            PanelItem::Mic => {
                self.toggle_mic(platform);
                Effect::None
            }
            PanelItem::Projection(mode) => {
                self.message = match platform.set_projection(mode) {
                    Ok(()) => Message::info(format!("Display mode: {}", mode.label())),
                    Err(e) => Message::error(format!("Display mode failed: {e}")),
                };
                Effect::None
            }
            PanelItem::Record => {
                let result = platform.open_screen_recorder();
                self.recorder = self.recorder.after_press(result.is_ok());
                self.message = match result {
                    Ok(()) => Message::info("Recording tool opened; start and stop there"),
                    Err(e) => Message::error(format!("Recording tool failed: {e}")),
                };
                Effect::None
            }
            PanelItem::Screenshot => Effect::Screenshot,
            PanelItem::CursorLock => Effect::ToggleCursorLock,
            PanelItem::Group(id) => Effect::LaunchGroup(id),
            PanelItem::Settings(page) => Effect::OpenSettings(page),
        }
    }

    /// Reads the state, flips it, and reads it back so the label shows what
    /// the system holds.
    fn toggle_mic(&mut self, platform: &dyn Platform) {
        let current = match platform.mic_muted() {
            Ok(muted) => muted,
            Err(e) => {
                self.mic = MicState::from_read(Err(e));
                self.message = self.mic_message();
                return;
            }
        };
        if let Err(e) = platform.set_mic_muted(!current) {
            self.mic = MicState::from_read(Err(e));
            self.message = self.mic_message();
            return;
        }
        self.mic = MicState::from_read(platform.mic_muted());
        self.message = match &self.mic {
            MicState::Muted => Message::info("Microphone muted"),
            MicState::Live => Message::info("Microphone on"),
            _ => self.mic_message(),
        };
    }

    fn mic_message(&self) -> Message {
        match &self.mic {
            MicState::NoDevice => Message::error("No microphone found"),
            MicState::Failed(why) => Message::error(format!("Microphone: {why}")),
            _ => Message::default(),
        }
    }

    /// Records the result of a screenshot.
    pub fn screenshot_done(&mut self, result: Result<PathBuf, PlatformError>) {
        self.message = match result {
            Ok(path) => Message::info(format!(
                "Saved {}",
                path.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            )),
            Err(e) => Message::error(format!("Screenshot failed: {e}")),
        };
    }

    /// Reports why a group could not be started.
    pub fn group_failed(&mut self, why: &str) {
        self.message = Message::error(why.to_owned());
        self.launching = None;
    }

    /// Shows the progress of the group the panel started.
    pub fn group_progress(&mut self, run: &RunState) {
        self.message = group_message(run);
        self.launching = if run.done {
            None
        } else {
            let total = run.results.len();
            let finished = run.results.iter().flatten().count();
            Some((run.group_id, format!("{finished} of {total}")))
        };
    }

    /// The content of the panel.
    pub fn view(&self, groups: &[(u64, String)], group_running: bool) -> PanelView {
        let tile = |item,
                    label: &str,
                    (state, icon, caption): (ItemState, &'static str, String),
                    toggle| {
            TileView {
                item,
                label: label.to_owned(),
                caption,
                icon,
                state,
                toggle,
            }
        };
        let (mic_state, mic_icon, mic_caption) = self.mic.tile();
        let record_caption = match self.recorder {
            RecorderState::Idle => "",
            RecorderState::Opened => "Opened",
        };
        let tiles = vec![
            tile(
                PanelItem::ShowDesktop,
                "Desktop",
                (ItemState::Normal, "show-desktop", String::new()),
                false,
            ),
            tile(
                PanelItem::Screenshot,
                "Screenshot",
                (ItemState::Normal, "screenshot", String::new()),
                false,
            ),
            tile(
                PanelItem::Record,
                "Record",
                (ItemState::Normal, "record", record_caption.to_owned()),
                false,
            ),
            tile(
                PanelItem::Mic,
                "Microphone",
                (mic_state, mic_icon, mic_caption.to_owned()),
                true,
            ),
            tile(
                PanelItem::CursorLock,
                "Cursor lock",
                self.cursor.tile(),
                true,
            ),
        ];
        let rows = groups
            .iter()
            .take(MAX_GROUPS)
            .map(|(id, name)| {
                let (state, caption) = match &self.launching {
                    Some((busy, caption)) if busy == id => (ItemState::Busy, caption.clone()),
                    _ if group_running => (ItemState::Disabled, String::new()),
                    _ => (ItemState::Normal, String::new()),
                };
                GroupRow {
                    id: *id,
                    name: name.clone(),
                    caption,
                    state,
                }
            })
            .collect();
        PanelView {
            tiles,
            mode: self.mode,
            single_display: self.displays == 1,
            groups_label: groups_heading(groups.len()),
            groups: rows,
            status: self.message.text.clone(),
            status_kind: if self.message.error {
                StatusKind::Error
            } else if self.message.busy {
                StatusKind::Busy
            } else {
                StatusKind::Info
            },
        }
    }
}

fn groups_heading(count: usize) -> String {
    match count {
        n if n > MAX_GROUPS => format!("App groups ({MAX_GROUPS} of {n})"),
        _ => "App groups".to_owned(),
    }
}
/// One line about a group launch: how many windows were placed and what went
/// wrong with the others.
pub fn group_message(run: &RunState) -> Message {
    let total = run.results.len();
    let finished = run.results.iter().flatten().count();
    if !run.done {
        return Message::busy(format!(
            "Starting {}: {finished} of {total} ready",
            run.group_name
        ));
    }
    if total == 0 {
        return Message::info(format!("{} has no applications", run.group_name));
    }
    let placed = run
        .results
        .iter()
        .flatten()
        .filter(|r| r.is_placed())
        .count();
    let first_problem = run
        .results
        .iter()
        .zip(&run.entry_names)
        .find_map(|(r, name)| match r {
            Some(r) if !r.is_placed() => Some(format!("{name}: {}", r.describe())),
            _ => None,
        });
    match first_problem {
        None => Message::info(format!("{}: {placed} of {total} placed", run.group_name)),
        Some(problem) => Message::error(format!(
            "{}: {placed} of {total} placed. {problem}",
            run.group_name
        )),
    }
}

/// Index of the display the panel docks on: the one named in the settings,
/// else the primary display, else the first. `None` without displays.
pub fn pick_display(displays: &[DisplayInfo], wanted: &str) -> Option<usize> {
    if !wanted.is_empty() {
        if let Some(i) = displays
            .iter()
            .position(|d| d.name.eq_ignore_ascii_case(wanted))
        {
            return Some(i);
        }
    }
    displays
        .iter()
        .position(|d| d.primary)
        .or(if displays.is_empty() { None } else { Some(0) })
}

/// The whole display rectangle, which a screenshot copies.
pub fn monitor_rect(display: &DisplayInfo) -> PxRect {
    PxRect::from_size(display.x, display.y, display.width, display.height)
}

/// The folder screenshots go to, from the setting and the pictures folder.
pub fn screenshot_folder(configured: &str) -> Option<PathBuf> {
    displaywise_platform::capture::screenshot_dir(configured, dirs::picture_dir())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::groups::launch::EntryResult;
    use crate::panel::fake::FakePlatform;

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

    #[test]
    fn display_choice_falls_back_to_primary() {
        let list = vec![
            display("\\\\.\\DISPLAY2", -1920, false),
            display("\\\\.\\DISPLAY1", 0, true),
        ];
        assert_eq!(pick_display(&list, ""), Some(1));
        assert_eq!(pick_display(&list, "\\\\.\\DISPLAY2"), Some(0));
        assert_eq!(pick_display(&list, "\\\\.\\display2"), Some(0), "case");
        assert_eq!(pick_display(&list, "\\\\.\\DISPLAY9"), Some(1), "missing");
        assert_eq!(pick_display(&[display("A", 0, false)], ""), Some(0));
        assert_eq!(pick_display(&[], "x"), None);
    }

    #[test]
    fn mic_toggle_flips_and_reads_back() {
        let p = FakePlatform::new();
        p.set_mic(Some(false));
        let mut m = Model::new();
        m.refresh_mic(&p);
        assert_eq!(m.mic, MicState::Live);
        assert_eq!(m.press(PanelItem::Mic, &p), Effect::None);
        assert_eq!(m.mic, MicState::Muted);
        assert_eq!(m.message.text, "Microphone muted");
        assert_eq!(p.mic(), Some(true));
        m.press(PanelItem::Mic, &p);
        assert_eq!(m.mic, MicState::Live);
        assert!(!m.message.error);
    }

    #[test]
    fn mic_without_a_device_reports_it() {
        let p = FakePlatform::new();
        p.set_mic(None);
        let mut m = Model::new();
        m.on_panel_opened(&p);
        assert_eq!(m.mic, MicState::NoDevice);
        m.press(PanelItem::Mic, &p);
        assert_eq!(m.message, Message::error("No microphone found"));
        let mic = m.view(&[], false).tiles[3].clone();
        assert_eq!(
            (mic.state, mic.icon, mic.caption.as_str()),
            (ItemState::Unavailable, "mic-off", "No microphone")
        );
    }

    #[test]
    fn mic_errors_are_shown() {
        let p = FakePlatform::new();
        p.set_mic(Some(false));
        p.fail_mic_write(true);
        let mut m = Model::new();
        m.press(PanelItem::Mic, &p);
        assert!(matches!(m.mic, MicState::Failed(_)));
        assert!(m.message.error && m.message.text.starts_with("Microphone:"));
        let view = m.view(&[], false);
        assert_eq!(view.status_kind, StatusKind::Error);
        assert_eq!(view.tiles[3].caption, "Error");
    }

    #[test]
    fn simple_actions_call_the_platform_and_report() {
        let p = FakePlatform::new();
        let mut m = Model::new();
        m.press(PanelItem::ShowDesktop, &p);
        assert_eq!(m.message.text, "Desktop toggled");
        m.press(PanelItem::Projection(ProjectionMode::Extend), &p);
        assert_eq!(m.message.text, "Display mode: Extend");
        m.press(PanelItem::Record, &p);
        assert_eq!(m.recorder, RecorderState::Opened);
        assert_eq!(p.calls(), ["show_desktop", "projection:Extend", "recorder"]);
        p.fail_actions(true);
        m.press(PanelItem::ShowDesktop, &p);
        assert!(m.message.error);
        m.press(PanelItem::Projection(ProjectionMode::Duplicate), &p);
        assert!(m.message.error);
    }

    #[test]
    fn recorder_state_machine() {
        let s = RecorderState::Idle;
        assert_eq!(s.after_press(true), RecorderState::Opened);
        assert_eq!(s.after_press(false), RecorderState::Idle);
        assert_eq!(
            RecorderState::Opened.after_press(false),
            RecorderState::Opened
        );
        assert_eq!(
            RecorderState::Opened.after_press(true),
            RecorderState::Opened
        );
        assert_eq!(RecorderState::Opened.on_panel_opened(), RecorderState::Idle);
        let p = FakePlatform::new();
        p.fail_actions(true);
        let mut m = Model::new();
        m.press(PanelItem::Record, &p);
        assert_eq!(m.recorder, RecorderState::Idle);
        assert!(m.message.error);
    }

    #[test]
    fn screenshot_and_group_presses_are_effects() {
        let p = FakePlatform::new();
        let mut m = Model::new();
        assert_eq!(m.press(PanelItem::Screenshot, &p), Effect::Screenshot);
        assert_eq!(m.press(PanelItem::Group(4), &p), Effect::LaunchGroup(4));
        assert!(p.calls().is_empty());
    }

    #[test]
    fn screenshot_result_shows_the_file_name_only() {
        let mut m = Model::new();
        m.screenshot_done(Ok(PathBuf::from("some")
            .join("dir")
            .join("DisplayWise-a.png")));
        assert_eq!(m.message, Message::info("Saved DisplayWise-a.png"));
        m.screenshot_done(Err(PlatformError::Os("disk full".into())));
        assert!(m.message.error && m.message.text.contains("disk full"));
    }

    #[test]
    fn view_lists_groups_and_blocks_them_while_one_runs() {
        let m = Model::new();
        let groups: Vec<(u64, String)> = (1..=8).map(|i| (i, format!("G{i}"))).collect();
        let view = m.view(&groups, false);
        assert_eq!(view.groups.len(), MAX_GROUPS);
        assert!(view.groups.iter().all(|g| g.state == ItemState::Normal));
        assert_eq!(view.groups_label, "App groups (6 of 8)");
        let busy = m.view(&groups, true);
        assert!(busy.groups.iter().all(|g| g.state == ItemState::Disabled));
        let none = m.view(&[], false);
        assert!(none.groups.is_empty());
        assert_eq!(none.groups_label, "App groups");
    }

    #[test]
    fn the_launching_group_is_busy_with_its_progress_and_the_others_wait() {
        let mut m = Model::new();
        let groups: Vec<(u64, String)> = vec![(1, "Code".into()), (2, "Writing".into())];
        m.group_progress(&run(false, vec![Some(EntryResult::Placed), None, None]));
        let view = m.view(&groups, true);
        assert_eq!(view.groups[0].state, ItemState::Busy);
        assert_eq!(view.groups[0].caption, "1 of 3");
        assert_eq!(view.groups[1].state, ItemState::Disabled);
        assert_eq!(view.status_kind, StatusKind::Busy);
        m.group_progress(&run(true, vec![Some(EntryResult::Placed); 3]));
        let view = m.view(&groups, false);
        assert!(view.groups.iter().all(|g| g.state == ItemState::Normal));
        assert_eq!(view.status, "Code: 3 of 3 placed");
        assert_eq!(view.status_kind, StatusKind::Info);
    }

    #[test]
    fn the_cursor_lock_tile_shows_its_state() {
        let mut m = Model::new();
        let tile = |m: &Model| m.view(&[], false).tiles[4].clone();
        let t = tile(&m);
        assert_eq!(
            (
                t.item,
                t.label.as_str(),
                t.caption.as_str(),
                t.state,
                t.toggle
            ),
            (
                PanelItem::CursorLock,
                "Cursor lock",
                "Off",
                ItemState::Normal,
                true
            )
        );
        m.cursor = CursorView::On("\\\\.\\DISPLAY2".to_owned());
        let t = tile(&m);
        assert_eq!(
            (t.caption.as_str(), t.state, t.icon),
            ("Display 2", ItemState::Active, "cursor-lock-filled")
        );
        m.cursor = CursorView::On("Panel".to_owned());
        assert_eq!(tile(&m).caption, "Panel");
        m.cursor = CursorView::Off;
        m.set_cursor(CursorView::On("\\\\.\\DISPLAY1".to_owned()));
        assert_eq!(m.message.text, "Cursor locked to Display 1");
        m.cursor = CursorView::Disabled;
        let t = tile(&m);
        assert_eq!(
            (t.state, t.caption.as_str()),
            (ItemState::Unavailable, "Turned off")
        );
    }

    #[test]
    fn the_cursor_lock_press_is_an_effect() {
        let p = FakePlatform::new();
        let mut m = Model::new();
        assert_eq!(m.press(PanelItem::CursorLock, &p), Effect::ToggleCursorLock);
        assert!(p.calls().is_empty());
    }

    #[test]
    fn the_settings_controls_open_their_page() {
        let p = FakePlatform::new();
        let mut m = Model::new();
        for page in [SettingsPage::QuickPanel, SettingsPage::AppGroups] {
            assert_eq!(
                m.press(PanelItem::Settings(page), &p),
                Effect::OpenSettings(page)
            );
        }
        assert!(p.calls().is_empty());
    }

    #[test]
    fn a_live_mic_is_lit_and_a_muted_one_is_not() {
        let mut m = Model::new();
        m.mic = MicState::Live;
        let t = m.view(&[], false).tiles[3].clone();
        assert_eq!(
            (t.label.as_str(), t.caption.as_str(), t.state, t.icon),
            ("Microphone", "On", ItemState::Active, "mic-filled")
        );
        m.mic = MicState::Muted;
        let t = m.view(&[], false).tiles[3].clone();
        assert_eq!(
            (t.caption.as_str(), t.state, t.icon),
            ("Muted", ItemState::Normal, "mic-off")
        );
    }

    #[test]
    fn the_tiles_follow_the_picked_sketch() {
        let mut m = Model::new();
        let view = m.view(&[], false);
        let labels: Vec<_> = view.tiles.iter().map(|t| t.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "Desktop",
                "Screenshot",
                "Record",
                "Microphone",
                "Cursor lock"
            ]
        );
        m.recorder = RecorderState::Opened;
        assert_eq!(m.view(&[], false).tiles[2].caption, "Opened");
    }

    #[test]
    fn one_display_marks_the_view_so_other_modes_show_disabled() {
        let mut m = Model::new();
        assert!(!m.view(&[], false).single_display, "unknown count");
        m.displays = 1;
        assert!(m.view(&[], false).single_display);
        m.displays = 2;
        assert!(!m.view(&[], false).single_display);
    }

    #[test]
    fn the_display_mode_is_read_with_the_query_and_none_on_failure() {
        let p = FakePlatform::new();
        let mut m = Model::new();
        p.set_mode(Some(ProjectionMode::Duplicate));
        m.on_panel_opened(&p);
        assert_eq!(m.view(&[], false).mode, Some(ProjectionMode::Duplicate));
        p.set_mode(None);
        m.refresh_mode(&p);
        assert_eq!(m.view(&[], false).mode, None);
        // the query never counts as an action
        assert!(p.calls().is_empty());
    }
    fn run(done: bool, results: Vec<Option<EntryResult>>) -> RunState {
        RunState {
            group_id: 1,
            group_name: "Code".to_owned(),
            entry_names: vec!["a.exe".to_owned(), "b.exe".to_owned(), "c.exe".to_owned()],
            results,
            done,
        }
    }

    #[test]
    fn group_messages_summarize_the_run() {
        let waiting = run(false, vec![Some(EntryResult::Placed), None, None]);
        assert_eq!(
            group_message(&waiting),
            Message::busy("Starting Code: 1 of 3 ready")
        );
        let good = run(
            true,
            vec![
                Some(EntryResult::Placed),
                Some(EntryResult::DisplayMissing),
                Some(EntryResult::Placed),
            ],
        );
        assert_eq!(group_message(&good), Message::info("Code: 3 of 3 placed"));
        let bad = run(
            true,
            vec![
                Some(EntryResult::Placed),
                Some(EntryResult::TimedOut),
                Some(EntryResult::LaunchFailed("gone".into())),
            ],
        );
        let msg = group_message(&bad);
        assert!(msg.error);
        assert!(msg
            .text
            .starts_with("Code: 1 of 3 placed. b.exe: timed out"));
        let empty = RunState {
            entry_names: vec![],
            ..run(true, vec![])
        };
        assert_eq!(
            group_message(&empty),
            Message::info("Code has no applications")
        );
    }

    #[test]
    fn folder_setting_wins_over_the_pictures_folder() {
        assert_eq!(screenshot_folder("X:/a"), Some(PathBuf::from("X:/a")));
    }
}
