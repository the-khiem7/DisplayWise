//! The thread that joins the panel window, the model and the platform.

use super::model::{monitor_rect, pick_display, screenshot_folder, CursorView, Effect, Model};
use super::PanelSettings;
use crate::cursor::CursorHandle;
use crate::groups::runner::{GroupRunner, RunState};
use displaywise_platform::geometry::PxRect;
use displaywise_platform::hotkey;
use displaywise_platform::panel_host::{CloseReason, PanelEvent, PanelHost};
use displaywise_platform::panel_layout::{dock_area, dock_margin, dock_rect, layout, SettingsPage};
use displaywise_platform::Platform;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Time the panel needs to leave the screen before a screenshot is taken.
const HIDE_WAIT: Duration = Duration::from_millis(250);
const POLL: Duration = Duration::from_millis(30);
/// How often the display mode is read again while the panel is open: the
/// display switch applies a mode some time after it was asked to.
const MODE_POLL: Duration = Duration::from_millis(500);

/// Opens the settings window at a page.
pub type SettingsOpener = Arc<dyn Fn(SettingsPage) + Send + Sync>;

enum Command {
    Toggle,
    Open,
    #[cfg_attr(not(test), allow(dead_code))]
    Close,
    Apply(PanelSettings, Vec<(u64, String)>),
    SetOpener(SettingsOpener),
    Stop,
}

/// Facts about the panel, for the settings window and for tests.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PanelInfo {
    pub open: bool,
    /// Window handle while open.
    pub window: isize,
    /// Rectangle the panel body was placed at; the window is larger by the
    /// shadow margin (`panel_layout::surface_rect`).
    pub rect: Option<PxRect>,
    /// Work area of the dock display.
    pub work: Option<PxRect>,
    /// Name of the dock display.
    pub display: String,
    pub dpi: u32,
    /// Why the last close happened.
    pub last_close: Option<CloseReason>,
    /// Text about the hotkey: empty when fine.
    pub hotkey_status: String,
    /// The settings page the panel asked for last.
    pub settings_page: Option<SettingsPage>,
}

struct Inner {
    commands: Sender<Command>,
    info: Arc<Mutex<PanelInfo>>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl Drop for Inner {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Stop);
        if let Some(thread) = self.thread.lock().ok().and_then(|mut t| t.take()) {
            let _ = thread.join();
        }
    }
}

/// Handle of the panel thread. Cloning gives another handle to the same
/// panel; the thread ends with the last handle.
#[derive(Clone)]
pub struct PanelHandle(Arc<Inner>);

impl PanelHandle {
    /// Starts the panel thread. When the window thread cannot start, the
    /// handle does nothing.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn spawn(
        platform: Arc<dyn Platform>,
        runner: GroupRunner,
        settings: PanelSettings,
        groups: Vec<(u64, String)>,
    ) -> PanelHandle {
        Self::spawn_with_cursor(platform, runner, settings, groups, None)
    }

    /// Like [PanelHandle::spawn], with the cursor tools the lock button drives.
    pub fn spawn_with_cursor(
        platform: Arc<dyn Platform>,
        runner: GroupRunner,
        settings: PanelSettings,
        groups: Vec<(u64, String)>,
        cursor: Option<CursorHandle>,
    ) -> PanelHandle {
        let (commands, receiver) = channel();
        let info = Arc::new(Mutex::new(PanelInfo::default()));
        let thread_info = Arc::clone(&info);
        let thread = std::thread::Builder::new()
            .name("displaywise-panel-control".to_owned())
            .spawn(move || {
                run(
                    receiver,
                    platform,
                    runner,
                    settings,
                    groups,
                    cursor,
                    thread_info,
                )
            })
            .map_err(|e| eprintln!("panel thread not started: {e}"))
            .ok();
        PanelHandle(Arc::new(Inner {
            commands,
            info,
            thread: Mutex::new(thread),
        }))
    }

    /// Opens the panel, or closes it when it is open.
    pub fn toggle(&self) {
        let _ = self.0.commands.send(Command::Toggle);
    }

    /// Opens the panel.
    pub fn open(&self) {
        let _ = self.0.commands.send(Command::Open);
    }

    /// Closes the panel.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn close(&self) {
        let _ = self.0.commands.send(Command::Close);
    }

    /// Gives the panel new settings and the current group list.
    pub fn apply(&self, settings: PanelSettings, groups: Vec<(u64, String)>) {
        let _ = self.0.commands.send(Command::Apply(settings, groups));
    }

    /// Sets what opens the settings window when a panel control asks for it.
    pub fn set_settings_opener(&self, opener: SettingsOpener) {
        let _ = self.0.commands.send(Command::SetOpener(opener));
    }

    /// The current facts about the panel.
    pub fn info(&self) -> PanelInfo {
        self.0.info.lock().map(|i| i.clone()).unwrap_or_default()
    }
}

struct Controller {
    platform: Arc<dyn Platform>,
    runner: GroupRunner,
    host: PanelHost,
    settings: PanelSettings,
    groups: Vec<(u64, String)>,
    model: Model,
    info: Arc<Mutex<PanelInfo>>,
    open: bool,
    rect: PxRect,
    monitor: PxRect,
    work: PxRect,
    dpi: u32,
    /// Group the panel started and whose progress it shows.
    watching: Option<u64>,
    last_run: Option<RunState>,
    hotkey_applied: Option<(bool, String)>,
    cursor: Option<CursorHandle>,
    opener: Option<SettingsOpener>,
    mode_read: Instant,
}

fn run(
    commands: Receiver<Command>,
    platform: Arc<dyn Platform>,
    runner: GroupRunner,
    settings: PanelSettings,
    groups: Vec<(u64, String)>,
    cursor: Option<CursorHandle>,
    info: Arc<Mutex<PanelInfo>>,
) {
    let (host, events) = match PanelHost::start() {
        Ok(started) => started,
        Err(e) => {
            eprintln!("quick panel unavailable: {e}");
            return;
        }
    };
    let mut c = Controller {
        platform,
        runner,
        host,
        settings,
        groups,
        model: Model::new(),
        info,
        open: false,
        rect: PxRect::from_size(0, 0, 0, 0),
        monitor: PxRect::from_size(0, 0, 0, 0),
        work: PxRect::from_size(0, 0, 0, 0),
        dpi: 96,
        watching: None,
        last_run: None,
        hotkey_applied: None,
        cursor,
        opener: None,
        mode_read: Instant::now(),
    };
    c.apply_hotkey();
    loop {
        match commands.recv_timeout(POLL) {
            Ok(command) => {
                if !c.command(command) {
                    break;
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        while let Ok(event) = events.try_recv() {
            c.event(event);
        }
        c.poll_group();
        c.poll_cursor();
        c.poll_mode();
        c.sync_window();
    }
    c.host.hide();
}

impl Controller {
    fn publish(&self, f: impl FnOnce(&mut PanelInfo)) {
        if let Ok(mut info) = self.info.lock() {
            f(&mut info);
        }
    }

    fn command(&mut self, command: Command) -> bool {
        match command {
            Command::Stop => return false,
            Command::Toggle => {
                if self.open {
                    self.close();
                } else {
                    self.open();
                }
            }
            Command::Open => self.open(),
            Command::Close => self.close(),
            Command::SetOpener(opener) => self.opener = Some(opener),
            Command::Apply(settings, groups) => {
                // a new look is drawn by opening the panel again
                let display_changed = settings.display != self.settings.display
                    || settings.appearance != self.settings.appearance;
                self.settings = settings;
                self.groups = groups;
                self.apply_hotkey();
                if !self.settings.enabled && self.open {
                    self.close();
                } else if self.open && display_changed {
                    self.close();
                    self.open();
                } else if self.open {
                    self.refresh();
                }
            }
        }
        true
    }

    /// Registers the hotkey when the settings changed it.
    fn apply_hotkey(&mut self) {
        let wanted = (self.settings.enabled, self.settings.hotkey.clone());
        if self.hotkey_applied.as_ref() == Some(&wanted) {
            return;
        }
        self.hotkey_applied = Some(wanted);
        if !self.settings.enabled || self.settings.hotkey.trim().is_empty() {
            // turned off, or cleared on purpose in the settings: no hotkey and no problem
            self.host.set_hotkey(None);
            self.publish(|i| i.hotkey_status.clear());
            return;
        }
        match hotkey::parse(&self.settings.hotkey) {
            Ok(h) => self.host.set_hotkey(Some(h)),
            Err(e) => {
                self.host.set_hotkey(None);
                let text = format!("Panel hotkey not set: {e}");
                eprintln!("{text}");
                self.publish(|i| i.hotkey_status = text);
            }
        }
    }

    fn open(&mut self) {
        if !self.settings.enabled || self.open {
            return;
        }
        let displays = match self.platform.displays() {
            Ok(list) => list,
            Err(e) => {
                eprintln!("quick panel: {e}");
                return;
            }
        };
        let Some(index) = pick_display(&displays, &self.settings.display) else {
            eprintln!("quick panel: no display found");
            return;
        };
        self.model.displays = displays.len();
        let display = &displays[index];
        self.monitor = monitor_rect(display);
        // read-only: an auto-hide taskbar slides in over the reported work area
        self.work = dock_area(
            display.work,
            self.monitor,
            &displaywise_platform::panel_host::autohide_bars(self.monitor),
        );
        self.dpi = display.dpi;
        self.model.on_panel_opened(self.platform.as_ref());
        self.mode_read = Instant::now();
        self.model.cursor = self.cursor_view();
        let view = self.model.view(&self.groups, self.runner.is_running());
        let l = layout(&view, self.dpi);
        self.rect = dock_rect(self.work, (l.width, l.height), dock_margin(self.dpi));
        self.host
            .show(view, self.rect, self.dpi, self.settings.appearance);
        self.platform.set_toast_avoid(Some(self.rect));
        self.open = true;
        self.watching = None;
        self.last_run = None;
        let (rect, work, dpi, name) = (self.rect, self.work, self.dpi, display.name.clone());
        self.publish(|i| {
            i.open = true;
            i.rect = Some(rect);
            i.work = Some(work);
            i.dpi = dpi;
            i.display = name;
            i.last_close = None;
        });
    }

    fn close(&mut self) {
        if self.open {
            self.host.hide();
            self.closed(None);
        }
    }

    fn closed(&mut self, reason: Option<CloseReason>) {
        self.open = false;
        self.platform.set_toast_avoid(None);
        self.watching = None;
        self.publish(|i| {
            i.open = false;
            i.window = 0;
            if reason.is_some() {
                i.last_close = reason;
            }
        });
    }

    fn event(&mut self, event: PanelEvent) {
        match event {
            PanelEvent::Click(item) => {
                if !self.open {
                    return;
                }
                match self.model.press(item, self.platform.as_ref()) {
                    Effect::None => {}
                    Effect::Screenshot => self.screenshot(),
                    Effect::LaunchGroup(id) => self.launch_group(id),
                    Effect::ToggleCursorLock => {
                        if let Some(cursor) = &self.cursor {
                            cursor.toggle();
                        }
                    }
                    Effect::OpenSettings(page) => {
                        self.close();
                        self.publish(|i| i.settings_page = Some(page));
                        if let Some(open) = &self.opener {
                            open(page);
                        }
                        return;
                    }
                }
                self.refresh();
            }
            PanelEvent::Closed(reason) => self.closed(Some(reason)),
            PanelEvent::Hotkey => {
                if self.open {
                    self.close();
                } else {
                    self.open();
                }
            }
            PanelEvent::HotkeyRegistered => self.publish(|i| i.hotkey_status.clear()),
            PanelEvent::HotkeyFailed(why) => {
                eprintln!("{why}");
                self.publish(|i| i.hotkey_status = why);
            }
        }
    }

    /// What the lock button shows now.
    fn cursor_view(&self) -> CursorView {
        let Some(cursor) = &self.cursor else {
            return CursorView::Disabled;
        };
        let info = cursor.info();
        match info.locked_display {
            Some(name) => CursorView::On(name),
            None if info.lock_enabled => CursorView::Off,
            None => CursorView::Disabled,
        }
    }

    /// Shows a change of the lock made by the hotkey, the settings or a
    /// session change while the panel is open.
    fn poll_cursor(&mut self) {
        if !self.open {
            return;
        }
        let shown = self.cursor_view();
        if shown == self.model.cursor {
            return;
        }
        self.model.set_cursor(shown);
        self.refresh();
    }

    /// Reads the display mode again now and then while the panel is open,
    /// so a mode applied by the display switch shows as selected.
    fn poll_mode(&mut self) {
        if !self.open || self.mode_read.elapsed() < MODE_POLL {
            return;
        }
        self.mode_read = Instant::now();
        let before = self.model.mode;
        self.model.refresh_mode(self.platform.as_ref());
        if self.model.mode != before {
            self.refresh();
        }
    }

    /// Publishes the window handle of the open panel.
    fn sync_window(&self) {
        if self.open {
            let window = self.host.window().unwrap_or(0);
            self.publish(|i| i.window = window);
        }
    }

    fn screenshot(&mut self) {
        let Some(dir) = screenshot_folder(&self.settings.screenshot_dir) else {
            self.model
                .screenshot_done(Err(displaywise_platform::PlatformError::Os(
                    "no folder for screenshots".into(),
                )));
            return;
        };
        // the panel steps aside so it is not part of the picture
        self.host.conceal(true);
        std::thread::sleep(HIDE_WAIT);
        let result = self.platform.screenshot(self.monitor, &dir);
        self.host.conceal(false);
        if let Ok(path) = &result {
            crate::notify::deliver(
                self.platform.as_ref(),
                crate::notify::screenshot_toast(path),
            );
        }
        self.model.screenshot_done(result);
    }

    fn launch_group(&mut self, id: u64) {
        match self
            .runner
            .start_from(id, crate::groups::runner::Origin::Panel)
        {
            Ok(()) => {
                self.watching = Some(id);
                self.last_run = None;
            }
            Err(why) => self.model.group_failed(&why),
        }
    }

    fn poll_group(&mut self) {
        let Some(id) = self.watching else {
            return;
        };
        if !self.open {
            self.watching = None;
            return;
        }
        let Some(run) = self.runner.snapshot().filter(|r| r.group_id == id) else {
            return;
        };
        if self.last_run.as_ref() != Some(&run) {
            self.model.group_progress(&run);
            self.last_run = Some(run.clone());
            self.refresh();
        }
        if run.done {
            self.watching = None;
        }
    }

    /// Sends the current content to the window.
    fn refresh(&mut self) {
        if !self.open {
            return;
        }
        let view = self.model.view(&self.groups, self.runner.is_running());
        let l = layout(&view, self.dpi);
        self.rect = dock_rect(self.work, (l.width, l.height), dock_margin(self.dpi));
        self.host.update(view, self.rect);
        self.platform.set_toast_avoid(Some(self.rect));
        let rect = self.rect;
        self.publish(|i| i.rect = Some(rect));
    }
}
