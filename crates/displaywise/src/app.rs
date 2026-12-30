//! Tray icon and settings window.

use crate::config::Config;
use crate::cursor::{CursorHandle, CursorSettings};
use crate::groups::runner::{GroupRunner, Origin};
use crate::notify::{self, Feedback, RunEnd};
use crate::panel::{PanelHandle, PanelSettings};
use crate::settings::model::{self, GroupEditor};
use crate::settings::{first_run, Effect, Env, Page, SettingsUi};
use crate::switcher::SwitcherHandle;
use crate::tray_menu::{self, BuiltMenu, Command, TrayState};
use crate::ui::widgets::{Severity, Toast};
use crate::ui::{fonts, mark, style};
use crate::visibility::{Action, WindowVisibility};
use displaywise_platform::panel_layout::SettingsPage;
use displaywise_platform::shell_open::{open_multitasking_settings, ShellOpener, UriOpener};
#[cfg(not(windows))]
use displaywise_platform::theme;
use displaywise_platform::theme::Theme;
use displaywise_platform::toast::ToastAction;
use displaywise_platform::tokens::size;
use displaywise_platform::{DisplayInfo, Platform};
use eframe::egui;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tray_icon::menu::{MenuEvent, MenuId};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

/// Builds the tray icon from the brand mark (teal rounded square, two panes).
fn tray_icon_image() -> Icon {
    const SIZE: u32 = 32;
    Icon::from_rgba(mark::mark_rgba(SIZE), SIZE, SIZE).expect("icon buffer matches its size")
}

/// The groups as the panel lists them.
fn group_list(config: &Config) -> Vec<(u64, String)> {
    config
        .groups
        .iter()
        .map(|g| (g.id, g.name.clone()))
        .collect()
}

/// The settings window size in points (client area); with the title bar the
/// framed window is about 880 by 640.
pub const SETTINGS_SIZE: [f32; 2] = [size::WINDOW_WIDTH, size::WINDOW_HEIGHT - 32.0];

/// The smallest settings window (client area).
pub const SETTINGS_MIN: [f32; 2] = [size::WINDOW_MIN_WIDTH, size::WINDOW_MIN_HEIGHT - 32.0];

/// Shows the settings window and gives it the focus; centred the first time.
fn show_settings(ctx: &egui::Context, placed: &AtomicBool) {
    if !placed.swap(true, Ordering::SeqCst) {
        let pos = egui::ViewportCommand::center_on_screen(ctx)
            .unwrap_or(egui::ViewportCommand::OuterPosition([120.0, 120.0].into()));
        ctx.send_viewport_cmd(pos);
    }
    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
}

/// The theme from the appearance settings and the system values (read only).
fn resolve_theme(config: &Config) -> Theme {
    #[cfg(windows)]
    let system = displaywise_platform::windows_theme::WindowsValues;
    #[cfg(not(windows))]
    let system = theme::FixedValues::default();
    Theme::resolve(config.appearance.preferences(), &system)
}

/// Something the tray menu, the quick panel or a toast asked the window for.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Request {
    Page(Page),
    NewGroup,
    Toast(ToastAction),
}

/// What the tray menu shows for the configuration and the feature states.
fn tray_state(
    config: &Config,
    cursor: &crate::cursor::CursorInfo,
    panel_hotkey_ok: bool,
) -> TrayState {
    TrayState {
        panel_enabled: config.panel.enabled,
        panel_hotkey: if config.panel.enabled && panel_hotkey_ok {
            config.hotkeys.quick_panel.clone()
        } else {
            String::new()
        },
        lock_enabled: cursor.lock_enabled,
        locked: cursor.locked(),
        lock_hotkey: if cursor.lock_enabled && cursor.hotkey_status.is_empty() {
            config.hotkeys.lock_cursor.clone()
        } else {
            String::new()
        },
        groups: group_list(config),
    }
}

/// The DPI of the primary display, where the taskbar and its menu are.
fn menu_dpi(displays: &[DisplayInfo]) -> u32 {
    displays
        .iter()
        .find(|d| d.primary)
        .or(displays.first())
        .map_or(96, |d| d.dpi)
}

/// Application state: the tray icon plus the settings window contents.
pub struct DisplayWiseApp {
    platform: Arc<dyn Platform>,
    config_path: Option<PathBuf>,
    config: Config,
    autostart: Option<bool>,
    switcher: SwitcherHandle,
    runner: GroupRunner,
    panel: PanelHandle,
    cursor: CursorHandle,
    shown_lock: (bool, Option<String>),
    /// The state and DPI the tray menu was built for.
    shown_menu: Option<(TrayState, u32)>,
    menu: Option<BuiltMenu>,
    commands: Arc<Mutex<HashMap<MenuId, Command>>>,
    requests: Arc<Mutex<Vec<Request>>>,
    quitting: Arc<AtomicBool>,
    placed: Arc<AtomicBool>,
    /// The settings page the quick panel asked for; taken once.
    settings_page: Arc<Mutex<Option<SettingsPage>>>,
    visibility: WindowVisibility,
    view: SettingsUi,
    theme: Theme,
    theme_checked: f64,
    displays: Vec<DisplayInfo>,
    welcome_shown: bool,
    feedback: Feedback,
    roots: Vec<(PathBuf, &'static str)>,
    _tray: TrayIcon,
}

/// Position of the window before it is first shown from the tray.
pub const OFFSCREEN: f32 = -32000.0;

impl DisplayWiseApp {
    /// Creates the tray icon and wires its menu to the window.
    pub fn new(
        ctx: &egui::Context,
        platform: Arc<dyn Platform>,
        config_path: Option<PathBuf>,
        config: Config,
        switcher: SwitcherHandle,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let displays = platform.displays().unwrap_or_default();
        let first_state = tray_state(&config, &Default::default(), true);
        let dpi = menu_dpi(&displays);
        let built = tray_menu::build(&tray_menu::entries(&first_state), dpi)?;
        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(built.menu.clone()))
            .with_tooltip("DisplayWise")
            .with_icon(tray_icon_image())
            .build()?;
        let commands = Arc::new(Mutex::new(built.commands.clone()));

        ctx.set_fonts(fonts::definitions(&fonts::SystemFonts::new()).0);
        let theme = resolve_theme(&config);
        style::apply(ctx, &theme);

        let quitting = Arc::new(AtomicBool::new(false));
        let placed = Arc::new(AtomicBool::new(false));
        let requests: Arc<Mutex<Vec<Request>>> = Arc::default();
        let repaint_ctx = ctx.clone();
        let runner = GroupRunner::new(Arc::clone(&platform), move || repaint_ctx.request_repaint());
        runner.sync(&config.groups, config.app_groups.launch_timeout_secs);
        let cursor_ctx = ctx.clone();
        let cursor = CursorHandle::spawn(
            Arc::clone(&platform),
            CursorSettings::from_config(&config),
            move || cursor_ctx.request_repaint(),
        );
        let panel = PanelHandle::spawn_with_cursor(
            Arc::clone(&platform),
            runner.clone(),
            PanelSettings::from_config(&config),
            group_list(&config),
            Some(cursor.clone()),
        );
        let settings_page: Arc<Mutex<Option<SettingsPage>>> = Arc::default();
        {
            let (ctx, placed, page) =
                (ctx.clone(), Arc::clone(&placed), Arc::clone(&settings_page));
            panel.set_settings_opener(Arc::new(move |wanted| {
                if let Ok(mut p) = page.lock() {
                    *p = Some(wanted);
                }
                show_settings(&ctx, &placed);
                ctx.request_repaint();
            }));
        }
        {
            // a pressed toast button comes back here from the toast thread
            let (ctx, requests) = (ctx.clone(), Arc::clone(&requests));
            platform.set_toast_handler(Arc::new(move |action| {
                if let Ok(mut r) = requests.lock() {
                    r.push(Request::Toast(action));
                }
                ctx.request_repaint();
            }));
        }
        {
            let ctx = ctx.clone();
            let quitting = Arc::clone(&quitting);
            let placed = Arc::clone(&placed);
            let panel = panel.clone();
            let cursor = cursor.clone();
            let runner = runner.clone();
            let commands = Arc::clone(&commands);
            let requests = Arc::clone(&requests);
            let platform = Arc::clone(&platform);
            MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
                let command = commands.lock().ok().and_then(|c| c.get(&event.id).copied());
                let ask = |r: Request| {
                    if let Ok(mut q) = requests.lock() {
                        q.push(r);
                    }
                };
                match command {
                    Some(Command::QuickPanel) => panel.toggle(),
                    Some(Command::ToggleLock) => cursor.toggle(),
                    Some(Command::Launch(id)) => {
                        if let Err(e) = runner.start_from(id, Origin::Tray) {
                            notify::deliver(
                                platform.as_ref(),
                                notify::error_toast("Could not launch the group", e),
                            );
                        }
                    }
                    Some(Command::NewGroup) => {
                        ask(Request::NewGroup);
                        show_settings(&ctx, &placed);
                    }
                    Some(Command::Settings) => show_settings(&ctx, &placed),
                    Some(Command::About) => {
                        ask(Request::Page(Page::About));
                        show_settings(&ctx, &placed);
                    }
                    Some(Command::Quit) => {
                        quitting.store(true, Ordering::SeqCst);
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    None => {}
                }
                ctx.request_repaint();
            })));
        }

        let autostart = platform.autostart_enabled().ok();
        let view = SettingsUi::new(&config);
        Ok(Self {
            platform,
            config_path,
            config,
            autostart,
            switcher,
            runner,
            panel,
            cursor,
            shown_lock: (false, None),
            shown_menu: Some((first_state, dpi)),
            menu: Some(built),
            commands,
            requests,
            quitting,
            placed,
            settings_page,
            visibility: WindowVisibility::new(),
            view,
            theme,
            theme_checked: 0.0,
            displays,
            welcome_shown: false,
            feedback: Feedback::default(),
            roots: model::known_roots(),
            _tray: tray,
        })
    }

    /// Rebuilds the tray menu when what it shows changed.
    fn refresh_tray_menu(&mut self) {
        let info = self.cursor.info();
        let panel_ok = self.panel.info().hotkey_status.is_empty();
        let state = tray_state(&self.config, &info, panel_ok);
        let dpi = menu_dpi(&self.displays);
        if self.shown_menu.as_ref() == Some(&(state.clone(), dpi)) {
            return;
        }
        match tray_menu::build(&tray_menu::entries(&state), dpi) {
            Ok(built) => {
                self._tray.set_menu(Some(Box::new(built.menu.clone())));
                if let Ok(mut c) = self.commands.lock() {
                    *c = built.commands.clone();
                }
                // the old menu and then its bitmaps go only now
                self.menu = Some(built);
                self.shown_menu = Some((state, dpi));
            }
            Err(e) => eprintln!("tray menu not rebuilt: {e}"),
        }
    }

    fn save_config(&mut self) {
        let Some(path) = &self.config_path else {
            return;
        };
        match self.config.save_to(path) {
            Ok(()) => self.view.save_error = None,
            Err(e) => self.view.save_error = Some(e.to_string()),
        }
    }

    /// Hands the configuration to every feature and saves it.
    fn apply_config(&mut self, ctx: &egui::Context) {
        self.switcher
            .apply(self.config.switcher.settings(&self.config.appearance));
        self.panel.apply(
            PanelSettings::from_config(&self.config),
            group_list(&self.config),
        );
        self.cursor.apply(CursorSettings::from_config(&self.config));
        self.runner.sync(
            &self.config.groups,
            self.config.app_groups.launch_timeout_secs,
        );
        self.refresh_tray_menu();
        let theme = resolve_theme(&self.config);
        if theme != self.theme {
            self.theme = theme;
            style::apply(ctx, &theme);
        }
        self.save_config();
    }

    /// Registers the features' hotkeys again, or unregisters them while a
    /// hotkey box captures a combination.
    fn pause_hotkeys(&mut self, paused: bool) {
        let mut panel = PanelSettings::from_config(&self.config);
        let mut cursor = CursorSettings::from_config(&self.config);
        if paused {
            panel.hotkey.clear();
            cursor.hotkey.clear();
        }
        self.panel.apply(panel, group_list(&self.config));
        self.cursor.apply(cursor);
    }

    /// Shows the lock state in the tray: the menu label and the tooltip.
    fn sync_tray(&mut self) {
        self.refresh_tray_menu();
        let info = self.cursor.info();
        let now = (info.lock_enabled, info.locked_display.clone());
        if now == self.shown_lock {
            return;
        }
        self.shown_lock = now;
        let _ = self._tray.set_tooltip(Some(info.tooltip()));
    }

    fn env(&self) -> Env {
        let config_folder = self
            .config_path
            .as_ref()
            .and_then(|p| p.parent())
            .map(|p| model::friendly_path(p, &self.roots))
            .unwrap_or_else(|| "Not available".to_owned());
        Env {
            version: env!("CARGO_PKG_VERSION").to_owned(),
            autostart: self.autostart,
            displays: self.displays.clone(),
            cursor: self.cursor.info(),
            panel_hotkey_status: self.panel.info().hotkey_status,
            run: self.runner.snapshot(),
            config_folder,
            screenshot_folder: model::screenshot_text(
                &self.config.panel.screenshot_dir,
                &self.roots,
            ),
        }
    }

    fn open(&mut self, target: &str, what: &str) {
        if let Err(e) = ShellOpener.open(target) {
            self.view.toast(
                Severity::Error,
                format!("Could not open {what}"),
                e.to_string(),
            );
        }
    }

    fn run_effect(&mut self, ctx: &egui::Context, effect: Effect) {
        match effect {
            Effect::ConfigChanged => self.apply_config(ctx),
            Effect::RetrySave => self.save_config(),
            Effect::PauseHotkeys(paused) => self.pause_hotkeys(paused),
            Effect::SetAutostart(on) => match self.platform.set_autostart(on) {
                Ok(()) => self.autostart = Some(on),
                Err(e) => self.view.toast(
                    Severity::Error,
                    "Could not change Start with Windows",
                    e.to_string(),
                ),
            },
            Effect::OpenConfigFolder => {
                if let Some(dir) = self.config_path.as_ref().and_then(|p| p.parent()) {
                    let dir = dir.to_string_lossy().into_owned();
                    self.open(&dir, "the folder");
                }
            }
            Effect::OpenScreenshotFolder => {
                let dir = if self.config.panel.screenshot_dir.trim().is_empty() {
                    dirs::picture_dir().map(|d| d.join("DisplayWise"))
                } else {
                    Some(PathBuf::from(self.config.panel.screenshot_dir.trim()))
                };
                match dir {
                    Some(d) if d.is_dir() => {
                        let d = d.to_string_lossy().into_owned();
                        self.open(&d, "the folder");
                    }
                    _ => self.view.toast(
                        Severity::Info,
                        "No screenshots yet",
                        "The folder is made with the first screenshot.",
                    ),
                }
            }
            Effect::OpenMultitasking => {
                if let Err(e) = open_multitasking_settings(&ShellOpener) {
                    self.view.toast(
                        Severity::Error,
                        "Could not open the Windows settings",
                        e.to_string(),
                    );
                }
            }
            Effect::OpenUrl(url) => self.open(url, "the page"),
            Effect::ToggleLock => self.cursor.toggle(),
            Effect::OpenPanel => self.panel.open(),
            Effect::Launch(id) => {
                self.runner.sync(
                    &self.config.groups,
                    self.config.app_groups.launch_timeout_secs,
                );
                if let Err(e) = self.runner.start(id) {
                    self.view
                        .toast(Severity::Error, "Could not launch the group", e);
                }
            }
            Effect::NewGroup => match self.platform.top_level_windows(true) {
                Ok(all) => self.view.editor = Some(GroupEditor::new_group(all)),
                Err(e) => self.view.toast(
                    Severity::Error,
                    "Could not list the open windows",
                    e.to_string(),
                ),
            },
            Effect::RefreshWindows => match self.platform.top_level_windows(true) {
                Ok(all) => {
                    if let Some(ed) = self.view.editor.as_mut() {
                        ed.refresh(all);
                    }
                }
                Err(e) => self.view.toast(
                    Severity::Error,
                    "Could not list the open windows",
                    e.to_string(),
                ),
            },
            Effect::IdentifyDisplays => {
                self.displays = self.platform.displays().unwrap_or_default();
                if let Err(e) = notify::identify(self.platform.as_ref(), &self.displays) {
                    self.view.toast(
                        Severity::Error,
                        "Could not show the display numbers",
                        e.to_string(),
                    );
                }
            }
            Effect::FirstRunDone { settings } => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Title("DisplayWise Settings".into()));
                ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(SETTINGS_MIN.into()));
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(SETTINGS_SIZE.into()));
                if !settings {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                }
            }
        }
    }

    /// The toasts for a finished launch and a change of the cursor lock.
    fn feedback(&mut self) {
        let info = self.cursor.info();
        let hotkey = if info.hotkey_status.is_empty() {
            self.config.hotkeys.lock_cursor.clone()
        } else {
            String::new()
        };
        for t in self.feedback.cursor(&info, &self.displays, &hotkey) {
            notify::deliver(self.platform.as_ref(), t);
        }
        let run = self.runner.snapshot();
        match self.feedback.run(run.as_ref(), self.runner.origin()) {
            None => {}
            Some(RunEnd::Native(t)) => notify::deliver(self.platform.as_ref(), t),
            Some(RunEnd::Settings(run)) => {
                let (placed, total) = model::placed_count(&run);
                self.view.toasts.push(Toast {
                    severity: if placed == total {
                        Severity::Success
                    } else {
                        Severity::Warning
                    },
                    title: format!("{}: {placed} of {total} placed", run.group_name),
                    line: String::new(),
                    action: None,
                });
            }
        }
    }

    /// Carries out what the tray menu and the toasts asked for.
    fn requests(&mut self, ctx: &egui::Context) {
        let list = self
            .requests
            .lock()
            .map(|mut r| std::mem::take(&mut *r))
            .unwrap_or_default();
        for r in list {
            match r {
                Request::Page(p) => self.view.go(ctx, p),
                Request::NewGroup => {
                    self.view.go(ctx, Page::AppGroups);
                    self.run_effect(ctx, Effect::NewGroup);
                }
                Request::Toast(ToastAction::ShowGroupResult(_)) => {
                    self.view.go(ctx, Page::AppGroups);
                    show_settings(ctx, &self.placed);
                }
                Request::Toast(ToastAction::OpenFolder(dir)) => {
                    if let Err(e) = ShellOpener.open(&dir.to_string_lossy()) {
                        notify::deliver(
                            self.platform.as_ref(),
                            notify::error_toast("Could not open the folder", e.to_string()),
                        );
                    }
                }
            }
        }
    }
}
impl eframe::App for DisplayWiseApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // The system theme and the displays have no change notice here: read
        // them every 2 seconds.
        let now = ctx.input(|i| i.time);
        if now - self.theme_checked > 2.0 {
            self.theme_checked = now;
            self.displays = self.platform.displays().unwrap_or_default();
            let theme = resolve_theme(&self.config);
            if theme != self.theme {
                self.theme = theme;
                style::apply(ctx, &theme);
            }
        }
        self.sync_tray();
        self.feedback();
        self.requests(ctx);
        if let Some(page) = self.settings_page.lock().ok().and_then(|mut p| p.take()) {
            self.view.go(ctx, Page::from(page));
        }
        let close_requested = ctx.input(|i| i.viewport().close_requested());
        let quitting = self.quitting.load(Ordering::SeqCst);
        if close_requested && !quitting && self.view.first_run {
            first_run::finish(&mut self.view, &mut self.config, false);
            self.apply_config(ctx);
            ctx.send_viewport_cmd(egui::ViewportCommand::Title("DisplayWise Settings".into()));
            ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(SETTINGS_MIN.into()));
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(SETTINGS_SIZE.into()));
        }
        match self.visibility.frame(close_requested, quitting) {
            Action::None => {}
            Action::Hide => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                ctx.request_repaint();
            }
            Action::CancelCloseAndHide => {
                if self.view.end_capture() {
                    self.pause_hotkeys(false);
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            }
        }
        // The welcome shows once, right after the first frame hid the window.
        if self.view.first_run && !self.welcome_shown && !close_requested {
            self.welcome_shown = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(
                "Welcome to DisplayWise".into(),
            ));
            // the welcome is smaller than the settings window may be
            ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(first_run::SIZE.into()));
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(first_run::SIZE.into()));
            show_settings(ctx, &self.placed);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let env = self.env();
        let effects = self.view.show(ui, &mut self.config, &env);
        let ctx = ui.ctx().clone();
        for e in effects {
            self.run_effect(&ctx, e);
        }
        if env.run.as_ref().is_some_and(|r| !r.done) {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
    }
}
