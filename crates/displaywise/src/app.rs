//! Tray icon and settings window.

use crate::config::Config;
use crate::cursor::{CursorHandle, CursorSettings};
use crate::groups::runner::GroupRunner;
use crate::panel::{PanelHandle, PanelSettings};
use crate::settings::model::{self, GroupEditor};
use crate::settings::{first_run, Effect, Env, Page, SettingsUi};
use crate::switcher::SwitcherHandle;
use crate::ui::widgets::{Severity, Toast};
use crate::ui::{fonts, mark, style};
use crate::visibility::{Action, WindowVisibility};
use displaywise_platform::panel_layout::SettingsPage;
use displaywise_platform::shell_open::{open_multitasking_settings, ShellOpener, UriOpener};
#[cfg(not(windows))]
use displaywise_platform::theme;
use displaywise_platform::theme::Theme;
use displaywise_platform::tokens::size;
use displaywise_platform::Platform;
use eframe::egui;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuId, MenuItem, Submenu};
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
    lock_item: CheckMenuItem,
    shown_lock: (bool, Option<String>),
    group_menu: Submenu,
    group_items: Arc<Mutex<HashMap<MenuId, u64>>>,
    shown_groups: Vec<(u64, String)>,
    quitting: Arc<AtomicBool>,
    placed: Arc<AtomicBool>,
    /// The settings page the quick panel asked for; taken once.
    settings_page: Arc<Mutex<Option<SettingsPage>>>,
    visibility: WindowVisibility,
    view: SettingsUi,
    theme: Theme,
    theme_checked: f64,
    welcome_shown: bool,
    /// The last launch state turned into a toast: (group, done).
    toasted_run: Option<(u64, bool)>,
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
        let panel_item = MenuItem::new("Quick panel", true, None);
        let lock_item = CheckMenuItem::new(
            "Lock cursor to this display",
            config.cursor.lock_enabled,
            false,
            None,
        );
        let settings_item = MenuItem::new("Settings", true, None);
        let quit_item = MenuItem::new("Quit", true, None);
        let menu = Menu::new();
        let group_menu = Submenu::new("Launch group", false);
        menu.append_items(&[
            &panel_item,
            &lock_item,
            &group_menu,
            &settings_item,
            &quit_item,
        ])?;

        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("DisplayWise")
            .with_icon(tray_icon_image())
            .build()?;

        ctx.set_fonts(fonts::definitions(&fonts::SystemFonts::new()).0);
        let theme = resolve_theme(&config);
        style::apply(ctx, &theme);

        let quitting = Arc::new(AtomicBool::new(false));
        let handler_ctx = ctx.clone();
        let handler_quitting = Arc::clone(&quitting);
        let panel_id = panel_item.id().clone();
        let lock_id = lock_item.id().clone();
        let settings_id = settings_item.id().clone();
        let placed = Arc::new(AtomicBool::new(false));
        let quit_id = quit_item.id().clone();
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
        let handler_placed = Arc::clone(&placed);
        let handler_panel = panel.clone();
        let handler_cursor = cursor.clone();
        let group_items: Arc<Mutex<HashMap<MenuId, u64>>> = Arc::default();
        let handler_items = Arc::clone(&group_items);
        let handler_runner = runner.clone();
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            let group = handler_items
                .lock()
                .ok()
                .and_then(|items| items.get(&event.id).copied());
            if let Some(group_id) = group {
                if let Err(e) = handler_runner.start(group_id) {
                    eprintln!("{e}");
                }
            } else if event.id == panel_id {
                handler_panel.toggle();
            } else if event.id == lock_id {
                handler_cursor.toggle();
            } else if event.id == settings_id {
                show_settings(&handler_ctx, &handler_placed);
            } else if event.id == quit_id {
                handler_quitting.store(true, Ordering::SeqCst);
                handler_ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            handler_ctx.request_repaint();
        })));

        let autostart = platform.autostart_enabled().ok();
        let view = SettingsUi::new(&config);
        let mut app = Self {
            platform,
            config_path,
            config,
            autostart,
            switcher,
            runner,
            panel,
            cursor,
            lock_item,
            shown_lock: (false, None),
            group_menu,
            group_items,
            shown_groups: Vec::new(),
            quitting,
            placed,
            settings_page,
            visibility: WindowVisibility::new(),
            view,
            theme,
            theme_checked: 0.0,
            welcome_shown: false,
            toasted_run: None,
            roots: model::known_roots(),
            _tray: tray,
        };
        app.refresh_group_menu();
        Ok(app)
    }

    /// Rebuilds the tray entries that launch a group when the groups changed.
    fn refresh_group_menu(&mut self) {
        let wanted = group_list(&self.config);
        if wanted == self.shown_groups {
            return;
        }
        for item in self.group_menu.items() {
            if let Some(entry) = item.as_menuitem() {
                let _ = self.group_menu.remove(entry);
            }
        }
        let mut ids = HashMap::new();
        for (id, name) in &wanted {
            let item = MenuItem::new(name, true, None);
            if self.group_menu.append(&item).is_ok() {
                ids.insert(item.id().clone(), *id);
            }
        }
        self.group_menu.set_enabled(!wanted.is_empty());
        if let Ok(mut items) = self.group_items.lock() {
            *items = ids;
        }
        self.shown_groups = wanted;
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
        self.switcher.apply(self.config.switcher.settings());
        self.panel.apply(
            PanelSettings::from_config(&self.config),
            group_list(&self.config),
        );
        self.cursor.apply(CursorSettings::from_config(&self.config));
        self.runner.sync(
            &self.config.groups,
            self.config.app_groups.launch_timeout_secs,
        );
        self.refresh_group_menu();
        let theme = resolve_theme(&self.config);
        if theme != self.theme {
            self.theme = theme;
            style::apply(ctx, &theme);
        }
        self.save_config();
    }

    /// Shows the lock state in the tray: the check mark and the tooltip.
    fn sync_tray(&mut self) {
        let info = self.cursor.info();
        let now = (info.lock_enabled, info.locked_display.clone());
        if now == self.shown_lock {
            return;
        }
        self.shown_lock = now;
        self.lock_item.set_enabled(info.lock_enabled);
        self.lock_item.set_checked(info.locked());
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
            displays: self.platform.displays().unwrap_or_default(),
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
            Effect::FirstRunDone { settings } => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Title("DisplayWise Settings".into()));
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(SETTINGS_SIZE.into()));
                if !settings {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                }
            }
        }
    }

    /// A toast when a launch ends, with the count of placed windows.
    fn toast_finished_run(&mut self) {
        let Some(run) = self.runner.snapshot() else {
            return;
        };
        let now = (run.group_id, run.done);
        if self.toasted_run == Some(now) {
            return;
        }
        let first = self.toasted_run.is_none();
        self.toasted_run = Some(now);
        if !run.done || first {
            return;
        }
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

impl eframe::App for DisplayWiseApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.sync_tray();
        self.toast_finished_run();
        // The system theme has no change notice yet: read it every 2 seconds.
        let now = ctx.input(|i| i.time);
        if now - self.theme_checked > 2.0 {
            self.theme_checked = now;
            let theme = resolve_theme(&self.config);
            if theme != self.theme {
                self.theme = theme;
                style::apply(ctx, &theme);
            }
        }
        if let Some(page) = self.settings_page.lock().ok().and_then(|mut p| p.take()) {
            self.view.go(ctx, Page::from(page));
        }
        let close_requested = ctx.input(|i| i.viewport().close_requested());
        let quitting = self.quitting.load(Ordering::SeqCst);
        if close_requested && !quitting && self.view.first_run {
            first_run::finish(&mut self.view, &mut self.config, false);
            self.apply_config(ctx);
            ctx.send_viewport_cmd(egui::ViewportCommand::Title("DisplayWise Settings".into()));
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(SETTINGS_SIZE.into()));
        }
        match self.visibility.frame(close_requested, quitting) {
            Action::None => {}
            Action::Hide => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                ctx.request_repaint();
            }
            Action::CancelCloseAndHide => {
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
