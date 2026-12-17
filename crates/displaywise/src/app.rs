//! Tray icon and settings window.

use crate::config::Config;
use crate::groups::runner::GroupRunner;
use crate::groups_ui::GroupsPanel;
use crate::switcher::SwitcherHandle;
use displaywise_platform::Platform;
use eframe::egui;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, Submenu};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

/// Builds a simple round tray icon.
fn tray_icon_image() -> Icon {
    const SIZE: u32 = 32;
    let mut rgba = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    let c = (SIZE as f32 - 1.0) / 2.0;
    for y in 0..SIZE {
        for x in 0..SIZE {
            let d = ((x as f32 - c).powi(2) + (y as f32 - c).powi(2)).sqrt();
            if d <= 14.0 {
                rgba.extend_from_slice(&[0x2f, 0x80, 0xed, 0xff]);
            } else {
                rgba.extend_from_slice(&[0, 0, 0, 0]);
            }
        }
    }
    Icon::from_rgba(rgba, SIZE, SIZE).expect("icon buffer matches its size")
}

/// Application state: the tray icon plus the settings window contents.
pub struct DisplayWiseApp {
    platform: Arc<dyn Platform>,
    config_path: Option<PathBuf>,
    config: Config,
    autostart: bool,
    status: String,
    switcher: SwitcherHandle,
    groups_panel: GroupsPanel,
    group_menu: Submenu,
    group_items: Arc<Mutex<HashMap<MenuId, u64>>>,
    shown_groups: Vec<(u64, String)>,
    quitting: Arc<AtomicBool>,
    _tray: TrayIcon,
}

impl DisplayWiseApp {
    /// Creates the tray icon and wires its menu to the window.
    pub fn new(
        ctx: &egui::Context,
        platform: Arc<dyn Platform>,
        config_path: Option<PathBuf>,
        config: Config,
        switcher: SwitcherHandle,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let settings_item = MenuItem::new("Settings", true, None);
        let quit_item = MenuItem::new("Quit", true, None);
        let menu = Menu::new();
        let group_menu = Submenu::new("Launch group", false);
        menu.append_items(&[&group_menu, &settings_item, &quit_item])?;

        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("DisplayWise")
            .with_icon(tray_icon_image())
            .build()?;

        let quitting = Arc::new(AtomicBool::new(false));
        let handler_ctx = ctx.clone();
        let handler_quitting = Arc::clone(&quitting);
        let settings_id = settings_item.id().clone();
        let quit_id = quit_item.id().clone();
        let repaint_ctx = ctx.clone();
        let runner = GroupRunner::new(Arc::clone(&platform), move || repaint_ctx.request_repaint());
        runner.sync(&config.groups, config.app_groups.launch_timeout_secs);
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
            } else if event.id == settings_id {
                handler_ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                handler_ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            } else if event.id == quit_id {
                handler_quitting.store(true, Ordering::SeqCst);
                handler_ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            handler_ctx.request_repaint();
        })));

        let (autostart, status) = match platform.autostart_enabled() {
            Ok(value) => (value, String::new()),
            Err(e) => (false, format!("Could not read autostart: {e}")),
        };
        let groups_panel = GroupsPanel::new(Arc::clone(&platform), runner);
        let mut app = Self {
            platform,
            config_path,
            config,
            autostart,
            status,
            switcher,
            groups_panel,
            group_menu,
            group_items,
            shown_groups: Vec::new(),
            quitting,
            _tray: tray,
        };
        app.refresh_group_menu();
        Ok(app)
    }

    /// Rebuilds the tray entries that launch a group when the groups changed.
    fn refresh_group_menu(&mut self) {
        let wanted: Vec<(u64, String)> = self
            .config
            .groups
            .iter()
            .map(|g| (g.id, g.name.clone()))
            .collect();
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
            Ok(()) => self.status.clear(),
            Err(e) => self.status = format!("Could not save settings: {e}"),
        }
    }

    fn draw_settings(&mut self, ui: &mut egui::Ui) {
        ui.heading("DisplayWise settings");
        ui.add_space(8.0);

        let before = self.autostart;
        ui.checkbox(&mut self.autostart, "Start with Windows");
        if self.autostart != before {
            match self.platform.set_autostart(self.autostart) {
                Ok(()) => self.status.clear(),
                Err(e) => {
                    self.autostart = before;
                    self.status = format!("Could not change autostart: {e}");
                }
            }
        }

        ui.add_space(8.0);
        ui.heading("Window switcher");
        let before = self.config.switcher.clone();
        ui.checkbox(
            &mut self.config.switcher.enabled,
            "Show tiles while dragging a window",
        );
        ui.add_enabled_ui(self.config.switcher.enabled, |ui| {
            ui.checkbox(
                &mut self.config.switcher.halves,
                "Halves (left, right, top, bottom)",
            );
            ui.checkbox(&mut self.config.switcher.quarters, "Quarters (corners)");
        });
        if self.config.switcher != before {
            self.switcher.apply(self.config.switcher.settings());
            self.save_config();
        }

        ui.add_space(8.0);
        if self.groups_panel.show(ui, &mut self.config) {
            self.refresh_group_menu();
            self.save_config();
        }

        ui.add_space(8.0);
        let path_text = self
            .config_path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "unavailable".to_owned());
        ui.label(format!("Config file: {path_text}"));
        ui.label(format!(
            "Hotkeys: overlay {}, lock cursor {}",
            self.config.hotkeys.overlay_toggle, self.config.hotkeys.lock_cursor
        ));
        if !self.status.is_empty() {
            ui.add_space(8.0);
            ui.colored_label(egui::Color32::LIGHT_RED, &self.status);
        }
    }
}

impl eframe::App for DisplayWiseApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting.load(Ordering::SeqCst) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::ScrollArea::vertical().show(ui, |ui| self.draw_settings(ui));
    }
}
