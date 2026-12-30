//! Tray icon and settings window.

use crate::config::Config;
use crate::cursor::{other_hotkeys as cursor_other_hotkeys, CursorHandle, CursorSettings};
use crate::groups::runner::GroupRunner;
use crate::groups_ui::GroupsPanel;
use crate::panel::{other_hotkeys, PanelHandle, PanelSettings};
use crate::switcher::SwitcherHandle;
use crate::visibility::{Action, WindowVisibility};
use displaywise_platform::panel_layout::SettingsPage;
use displaywise_platform::shake;
use displaywise_platform::shell_open::open_multitasking_settings;
use displaywise_platform::Platform;
use eframe::egui;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuId, MenuItem, Submenu};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

/// True when (u, v) lies inside the rounded rectangle at (x, y) of size w by h with corner radius r.
fn in_round_rect(u: f32, v: f32, x: f32, y: f32, w: f32, h: f32, r: f32) -> bool {
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    let dx = (u - cx).abs() - (w / 2.0 - r);
    let dy = (v - cy).abs() - (h / 2.0 - r);
    dx.max(0.0).hypot(dy.max(0.0)) <= r && dx <= r && dy <= r
}

/// Colour of the brand mark at a point of its 64 by 64 drawing: a teal rounded square with two
/// side-by-side panes, the right one dimmed. `None` is outside the square.
fn mark_sample(u: f32, v: f32) -> Option<[u8; 4]> {
    const TEAL: [u8; 3] = [0x0a, 0x7f, 0x70];
    if !in_round_rect(u, v, 0.0, 0.0, 64.0, 64.0, 16.0) {
        return None;
    }
    if in_round_rect(u, v, 13.0, 13.0, 17.0, 38.0, 6.0) {
        return Some([0xff, 0xff, 0xff, 255]);
    }
    if in_round_rect(u, v, 34.0, 13.0, 17.0, 38.0, 6.0) {
        // White at 55 percent over the teal.
        let mix = |c: u8| (c as f32 * 0.45 + 255.0 * 0.55) as u8;
        return Some([mix(TEAL[0]), mix(TEAL[1]), mix(TEAL[2]), 255]);
    }
    Some([TEAL[0], TEAL[1], TEAL[2], 255])
}
/// The mark as RGBA pixels, drawn with 4 by 4 samples per pixel so the edges are smooth.
fn mark_rgba(size: u32) -> Vec<u8> {
    const N: u32 = 4;
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let (mut r, mut g, mut b, mut hits) = (0u32, 0u32, 0u32, 0u32);
            for sy in 0..N {
                for sx in 0..N {
                    let u = (x as f32 + (sx as f32 + 0.5) / N as f32) * 64.0 / size as f32;
                    let v = (y as f32 + (sy as f32 + 0.5) / N as f32) * 64.0 / size as f32;
                    if let Some(c) = mark_sample(u, v) {
                        r += c[0] as u32;
                        g += c[1] as u32;
                        b += c[2] as u32;
                        hits += 1;
                    }
                }
            }
            if hits == 0 {
                rgba.extend_from_slice(&[0, 0, 0, 0]);
            } else {
                let alpha = (hits * 255 / (N * N)) as u8;
                rgba.extend_from_slice(&[
                    (r / hits) as u8,
                    (g / hits) as u8,
                    (b / hits) as u8,
                    alpha,
                ]);
            }
        }
    }
    rgba
}

/// Builds the tray icon from the brand mark (teal rounded square, two panes).
fn tray_icon_image() -> Icon {
    const SIZE: u32 = 32;
    Icon::from_rgba(mark_rgba(SIZE), SIZE, SIZE).expect("icon buffer matches its size")
}
/// The groups as the panel lists them.
fn group_list(config: &Config) -> Vec<(u64, String)> {
    config
        .groups
        .iter()
        .map(|g| (g.id, g.name.clone()))
        .collect()
}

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

/// Text for a display in a list.
fn display_label(d: &displaywise_platform::DisplayInfo) -> String {
    format!(
        "{} {}x{}{}",
        d.name,
        d.width,
        d.height,
        if d.primary { " (primary)" } else { "" }
    )
}

/// Application state: the tray icon plus the settings window contents.
pub struct DisplayWiseApp {
    platform: Arc<dyn Platform>,
    config_path: Option<PathBuf>,
    config: Config,
    autostart: bool,
    status: String,
    /// Result of the last try to open the Windows multitasking settings.
    snap_status: String,
    switcher: SwitcherHandle,
    groups_panel: GroupsPanel,
    panel: PanelHandle,
    cursor: CursorHandle,
    lock_item: CheckMenuItem,
    shown_lock: (bool, Option<String>),
    hotkey_text: String,
    hotkey_error: String,
    lock_hotkey_text: String,
    lock_hotkey_error: String,
    group_menu: Submenu,
    group_items: Arc<Mutex<HashMap<MenuId, u64>>>,
    shown_groups: Vec<(u64, String)>,
    quitting: Arc<AtomicBool>,
    /// The settings section the quick panel asked for; scrolled to once.
    settings_page: Arc<Mutex<Option<SettingsPage>>>,
    visibility: WindowVisibility,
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

        let (autostart, status) = match platform.autostart_enabled() {
            Ok(value) => (value, String::new()),
            Err(e) => (false, format!("Could not read autostart: {e}")),
        };
        let groups_panel = GroupsPanel::new(Arc::clone(&platform), runner);
        let hotkey_text = config.hotkeys.quick_panel.clone();
        let lock_hotkey_text = config.hotkeys.lock_cursor.clone();
        let mut app = Self {
            platform,
            config_path,
            config,
            autostart,
            status,
            snap_status: String::new(),
            switcher,
            groups_panel,
            panel,
            cursor,
            lock_item,
            shown_lock: (false, None),
            hotkey_text,
            hotkey_error: String::new(),
            lock_hotkey_text,
            lock_hotkey_error: String::new(),
            group_menu,
            group_items,
            shown_groups: Vec::new(),
            quitting,
            settings_page,
            visibility: WindowVisibility::new(),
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
        self.panel
            .apply(PanelSettings::from_config(&self.config), wanted.clone());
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

    /// The quick panel section; true when a setting changed.
    fn draw_panel_settings(&mut self, ui: &mut egui::Ui) -> bool {
        let before = self.config.panel.clone();
        let hotkey_before = self.config.hotkeys.quick_panel.clone();
        ui.heading("Quick panel");
        ui.checkbox(
            &mut self.config.panel.enabled,
            "Enable the panel (tray menu and hotkey)",
        );
        let displays = self.platform.displays().unwrap_or_default();
        let shown = displays
            .iter()
            .find(|d| d.name == self.config.panel.display)
            .map_or_else(
                || {
                    if self.config.panel.display.is_empty() {
                        "Primary display".to_owned()
                    } else {
                        format!(
                            "{} (not connected, using primary)",
                            self.config.panel.display
                        )
                    }
                },
                display_label,
            );
        ui.add_enabled_ui(self.config.panel.enabled, |ui| {
            egui::ComboBox::from_label("Dock on display")
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    ui.selectable_value(
                        &mut self.config.panel.display,
                        String::new(),
                        "Primary display",
                    );
                    for d in &displays {
                        ui.selectable_value(
                            &mut self.config.panel.display,
                            d.name.clone(),
                            display_label(d),
                        );
                    }
                });
            ui.horizontal(|ui| {
                ui.label("Hotkey");
                if ui.text_edit_singleline(&mut self.hotkey_text).changed() {
                    match displaywise_platform::hotkey::validate(
                        &self.hotkey_text,
                        &other_hotkeys(&self.config),
                    ) {
                        Ok(h) => {
                            self.config.hotkeys.quick_panel = h.canonical();
                            self.hotkey_error.clear();
                        }
                        Err(e) => self.hotkey_error = e,
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.label("Screenshot folder");
                ui.add(
                    egui::TextEdit::singleline(&mut self.config.panel.screenshot_dir)
                        .hint_text("Pictures\\DisplayWise"),
                );
            });
            if ui.button("Open the panel now").clicked() {
                self.panel.open();
            }
        });
        let hotkey_note = if self.hotkey_error.is_empty() {
            self.panel.info().hotkey_status
        } else {
            self.hotkey_error.clone()
        };
        if !hotkey_note.is_empty() {
            ui.colored_label(egui::Color32::LIGHT_RED, hotkey_note);
        }
        self.config.panel != before || self.config.hotkeys.quick_panel != hotkey_before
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

    /// The cursor tools section; true when a setting changed.
    fn draw_cursor_settings(&mut self, ui: &mut egui::Ui) -> bool {
        let before = self.config.cursor.clone();
        let hotkey_before = self.config.hotkeys.lock_cursor.clone();
        let info = self.cursor.info();
        ui.heading("Cursor tools");
        ui.checkbox(
            &mut self.config.cursor.lock_enabled,
            "Enable the cursor lock (hotkey, panel button and tray entry)",
        );
        ui.add_enabled_ui(self.config.cursor.lock_enabled, |ui| {
            ui.horizontal(|ui| {
                ui.label("Lock hotkey");
                if ui
                    .text_edit_singleline(&mut self.lock_hotkey_text)
                    .changed()
                {
                    match displaywise_platform::hotkey::validate(
                        &self.lock_hotkey_text,
                        &cursor_other_hotkeys(&self.config),
                    ) {
                        Ok(h) => {
                            self.config.hotkeys.lock_cursor = h.canonical();
                            self.lock_hotkey_error.clear();
                        }
                        Err(e) => self.lock_hotkey_error = e,
                    }
                }
            });
            if ui.button("Lock or release now").clicked() {
                self.cursor.toggle();
            }
        });
        ui.label(match &info.locked_display {
            Some(name) => format!("Cursor locked to {name}"),
            None => "Cursor is free".to_owned(),
        });
        ui.checkbox(
            &mut self.config.cursor.shake_enabled,
            "Show a ring around the cursor after a shake",
        );
        ui.add_enabled(
            self.config.cursor.shake_enabled,
            egui::Slider::new(
                &mut self.config.cursor.shake_sensitivity,
                shake::SENSITIVITY_MIN..=shake::SENSITIVITY_MAX,
            )
            .text("Shake sensitivity"),
        );
        let note = if !self.lock_hotkey_error.is_empty() {
            self.lock_hotkey_error.clone()
        } else if !info.hotkey_status.is_empty() {
            info.hotkey_status.clone()
        } else {
            info.lock_error.clone()
        };
        if !note.is_empty() {
            ui.colored_label(egui::Color32::LIGHT_RED, note);
        }
        self.config.cursor != before || self.config.hotkeys.lock_cursor != hotkey_before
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
            "Show a layout panel while dragging a window",
        );
        ui.label(
            egui::RichText::new(
                "Drop the window on a box of the panel to place it in one of eight layouts (four quarters, left or right, top or bottom). With two or more displays the panel also has a button per display.",
            )
            .small(),
        );
        ui.label(egui::RichText::new(crate::snap_note::SNAP_NOTE).small());
        if ui.button(crate::snap_note::OPEN_BUTTON).clicked() {
            self.snap_status =
                match open_multitasking_settings(&displaywise_platform::shell_open::ShellOpener) {
                    Ok(()) => String::new(),
                    Err(e) => format!("Could not open the Windows settings: {e}"),
                };
        }
        if !self.snap_status.is_empty() {
            ui.colored_label(egui::Color32::LIGHT_RED, &self.snap_status);
        }
        if self.config.switcher != before {
            self.switcher.apply(self.config.switcher.settings());
            self.save_config();
        }

        let wanted = self.settings_page.lock().ok().and_then(|mut p| p.take());
        let anchor = |ui: &mut egui::Ui, page: SettingsPage| {
            if wanted == Some(page) {
                ui.allocate_response(egui::Vec2::ZERO, egui::Sense::hover())
                    .scroll_to_me(Some(egui::Align::TOP));
            }
        };
        ui.add_space(8.0);
        anchor(ui, SettingsPage::QuickPanel);
        if self.draw_panel_settings(ui) {
            self.panel.apply(
                PanelSettings::from_config(&self.config),
                group_list(&self.config),
            );
            self.save_config();
        }

        ui.add_space(8.0);
        if self.draw_cursor_settings(ui) {
            self.cursor.apply(CursorSettings::from_config(&self.config));
            self.save_config();
        }

        ui.add_space(8.0);
        anchor(ui, SettingsPage::AppGroups);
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
        self.sync_tray();
        let close_requested = ctx.input(|i| i.viewport().close_requested());
        let quitting = self.quitting.load(Ordering::SeqCst);
        match self.visibility.frame(close_requested, quitting) {
            Action::None => {}
            Action::Hide => ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false)),
            Action::CancelCloseAndHide => {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            }
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::ScrollArea::vertical().show(ui, |ui| self.draw_settings(ui));
    }
}

#[cfg(test)]
mod mark_tests {
    use super::mark_rgba;

    fn pixel(px: &[u8], size: usize, x: usize, y: usize) -> [u8; 4] {
        let o = (y * size + x) * 4;
        [px[o], px[o + 1], px[o + 2], px[o + 3]]
    }

    /// At both tray sizes the corners are transparent, the left pane is white, the right pane is a
    /// lighter teal and the gap between the panes is teal at 32 px and a blend of both panes at 16 px.
    #[test]
    fn mark_shows_two_panes_on_teal_at_16_and_32_px() {
        for size in [16usize, 32] {
            let px = mark_rgba(size as u32);
            let at = |u: f32, v: f32| {
                pixel(
                    &px,
                    size,
                    (u / 64.0 * size as f32) as usize,
                    (v / 64.0 * size as f32) as usize,
                )
            };
            assert_eq!(
                at(0.5, 0.5)[3],
                0,
                "corner is outside the rounded square (size {size})"
            );
            assert_eq!(
                at(21.0, 32.0),
                [0xff, 0xff, 0xff, 0xff],
                "left pane is white (size {size})"
            );
            let right = at(42.0, 32.0);
            assert!(
                right[0] > 0x60 && right[0] < 0xf0 && right[3] == 0xff,
                "right pane is dimmed (size {size})"
            );
            let gap = at(32.0, 32.0);
            assert!(
                gap != [0xff, 0xff, 0xff, 0xff],
                "the gap is not white (size {size})"
            );
            if size == 32 {
                assert_eq!(
                    gap,
                    [0x0a, 0x7f, 0x70, 0xff],
                    "gap between the panes is teal"
                );
            }
        }
    }
}
