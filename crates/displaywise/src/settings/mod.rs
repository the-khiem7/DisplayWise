//! The settings window of v0.2.0: a 240 point navigation pane on the left,
//! one page on the right, dialogs over a scrim and toasts in the bottom right
//! corner of the window. Also the welcome content shown once on the first
//! start.
//!
//! The window never calls the system itself. It reads an [`Env`] snapshot and
//! returns [`Effect`]s the app runs after the frame, so every page renders
//! and is tested without a window, a tray or a real setting.

pub mod first_run;
pub mod model;
mod pages;
mod parts;
#[cfg(test)]
mod snapshot;
#[cfg(test)]
mod tests;

use crate::config::Config;
use crate::ui::widgets::{self, DialogResult, Severity, Toast, ToastQueue};
use crate::ui::{c32, icons, mark};
use displaywise_platform::tokens::{motion, radius, size, space, typography};
use eframe::egui::{
    self, pos2, vec2, Color32, CornerRadius, Id, Key, Rect, Sense, Stroke, StrokeKind, Ui,
};
pub use model::{Effect, Env, Page};
use model::{GroupEditor, HotkeyRows};
use std::collections::HashSet;

/// A question the window asks before it acts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confirm {
    Reset,
    Delete(u64),
}

/// Everything the settings window keeps between frames.
pub struct SettingsUi {
    pub page: Page,
    /// When the page last changed (egui time), for the page motion.
    page_since: f64,
    pub hotkeys: HotkeyRows,
    pub editor: Option<GroupEditor>,
    pub confirm: Option<Confirm>,
    /// The screenshot folder being typed in its dialog.
    pub folder_edit: Option<String>,
    pub toasts: ToastQueue,
    /// The last save problem; shown as an info bar with `Try again`.
    pub save_error: Option<String>,
    /// The `Learn more` texts that are open.
    pub help_open: HashSet<&'static str>,
    /// True while the welcome content is shown instead of the pages.
    pub first_run: bool,
    /// True while the app's hotkeys are paused for a capture box.
    hotkeys_paused: bool,
    effects: Vec<Effect>,
}

impl SettingsUi {
    pub fn new(config: &Config) -> Self {
        Self {
            page: Page::General,
            page_since: f64::NEG_INFINITY,
            hotkeys: HotkeyRows::new(config),
            editor: None,
            confirm: None,
            folder_edit: None,
            toasts: ToastQueue::default(),
            save_error: None,
            help_open: HashSet::new(),
            first_run: !config.first_run_seen,
            hotkeys_paused: false,
            effects: Vec::new(),
        }
    }

    /// Shows a page, with the page motion.
    pub fn go(&mut self, ctx: &egui::Context, page: Page) {
        if self.page != page {
            self.page = page;
            self.page_since = ctx.input(|i| i.time);
        }
    }

    fn emit(&mut self, e: Effect) {
        if !self.effects.contains(&e) {
            self.effects.push(e);
        }
    }

    pub fn toast(&mut self, severity: Severity, title: impl Into<String>, line: impl Into<String>) {
        self.toasts.push(Toast {
            severity,
            title: title.into(),
            line: line.into(),
            action: None,
        });
    }

    /// Draws one frame into `ui` (the whole window) and returns what the app
    /// must do.
    pub fn show(&mut self, ui: &mut Ui, config: &mut Config, env: &Env) -> Vec<Effect> {
        self.hotkeys.sync(config);
        if self.first_run {
            first_run::show(self, ui, config, env);
        } else {
            self.shell(ui, config, env);
            self.dialogs(ui.ctx(), config, env);
        }
        self.toast_layer(ui.ctx());
        let capturing = self.hotkeys.captures.iter().any(|c| c.capturing);
        if capturing != self.hotkeys_paused {
            self.hotkeys_paused = capturing;
            self.emit(Effect::PauseHotkeys(capturing));
        }
        std::mem::take(&mut self.effects)
    }

    /// Ends every capture, for a window that hides; true when the app's
    /// hotkeys were paused and must be registered again.
    pub fn end_capture(&mut self) -> bool {
        for c in &mut self.hotkeys.captures {
            c.capturing = false;
        }
        std::mem::take(&mut self.hotkeys_paused)
    }

    fn shell(&mut self, ui: &mut Ui, config: &mut Config, env: &Env) {
        let p = parts::palette(ui);
        let full = ui.max_rect();
        let narrow = full.width() < size::NARROW_BREAKPOINT;
        let nav_w = if narrow {
            size::NAV_WIDTH_COMPACT
        } else {
            size::NAV_WIDTH
        };
        ui.painter()
            .rect_filled(full, CornerRadius::ZERO, c32(p.surface_base));
        let nav_rect = Rect::from_min_max(full.min, pos2(full.left() + nav_w, full.bottom()));
        let warn = self.hotkeys.any_problem(config, env);
        self.nav(ui, nav_rect, narrow, warn);

        // The page pane: a layer with a rounded top left corner and a border
        // on its left and top edges (the others lie on the window edge).
        let pane = Rect::from_min_max(pos2(nav_rect.right(), full.top()), full.max);
        ui.painter().rect(
            Rect::from_min_max(pane.min, pane.max + vec2(2.0, 2.0)),
            CornerRadius {
                nw: radius::LG as u8,
                ..CornerRadius::ZERO
            },
            c32(p.surface_layer),
            Stroke::new(size::STROKE, c32(p.stroke_card)),
            StrokeKind::Inside,
        );
        let t = widgets::theme(ui.ctx());
        let now = ui.input(|i| i.time);
        let dur = t.duration(motion::PAGE_MS) as f64;
        let progress = if dur <= 0.0 {
            1.0
        } else {
            ((now - self.page_since) / dur).clamp(0.0, 1.0) as f32
        };
        if progress < 1.0 {
            ui.ctx().request_repaint();
        }
        let eased = displaywise_platform::panel_motion::ease(motion::EASE_DECELERATE, progress);
        let rise = (1.0 - eased) * t.offset(motion::PAGE_OFFSET);
        let inner = Rect::from_min_max(
            pane.min + vec2(space::XL, 0.0),
            pane.max - vec2(space::XL - space::SM, 0.0),
        );
        let mut page_ui = ui.new_child(egui::UiBuilder::new().max_rect(inner));
        page_ui.set_clip_rect(pane.shrink(size::STROKE));
        if progress < 1.0 {
            page_ui.set_opacity(eased.max(0.05));
        }
        egui::ScrollArea::vertical()
            .id_salt(("page", self.page))
            .auto_shrink([false, false])
            .show(&mut page_ui, |ui| {
                ui.set_max_width((inner.width() - space::SM).min(size::PAGE_MAX));
                ui.add_space(space::XXL + rise);
                if let Some(err) = self.save_error.clone() {
                    let r = widgets::info_bar(
                        ui,
                        Severity::Error,
                        "Could not save settings.",
                        &err,
                        Some("Try again"),
                        false,
                    );
                    if r.action {
                        self.emit(Effect::RetrySave);
                    }
                    ui.add_space(space::SM);
                }
                pages::show(self, ui, config, env);
                ui.add_space(space::XL);
            });
    }

    fn nav(&mut self, ui: &mut Ui, rect: Rect, narrow: bool, warn: bool) {
        let p = parts::palette(ui);
        let mut nav_ui = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        let ui = &mut nav_ui;
        let list = ui.interact(Rect::NOTHING, Id::unique("dw-settings-nav"), Sense::hover());
        list.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TabList, true, "Settings pages"));
        // Header: the mark and the name.
        let mark_rect = Rect::from_min_size(
            rect.min + vec2(if narrow { 12.0 } else { 21.0 }, 13.0),
            vec2(24.0, 24.0),
        );
        mark::paint(ui, mark_rect);
        if !narrow {
            let g = ui.painter().layout_no_wrap(
                "DisplayWise".to_owned(),
                crate::ui::style::font(&typography::BODY_STRONG),
                c32(p.text_primary),
            );
            ui.painter().galley(
                pos2(
                    mark_rect.right() + space::MD,
                    mark_rect.center().y - g.size().y / 2.0,
                ),
                g,
                Color32::PLACEHOLDER,
            );
        }
        let item_w = rect.width() - 2.0 * space::SM;
        let left = rect.left() + space::SM;
        let mut focused = None;
        let mut ids = Vec::new();
        let mut clicked = None;
        for (i, page) in Page::ALL.iter().enumerate() {
            let top = if *page == Page::About {
                rect.bottom() - space::SM - size::NAV_ITEM
            } else {
                rect.top() + 53.0 + i as f32 * (size::NAV_ITEM + space::XXS)
            };
            let r = Rect::from_min_size(pos2(left, top), vec2(item_w, size::NAV_ITEM));
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r));
            let resp = widgets::nav_item(
                &mut child,
                page.icon(),
                page.title(),
                self.page == *page,
                item_w,
            );
            if *page == Page::Hotkeys && warn {
                let c = pos2(r.right() - space::MD - size::ICON_SM / 2.0, r.center().y);
                let at = if narrow {
                    pos2(r.right() - 6.0, r.top() + 8.0)
                } else {
                    c
                };
                icons::paint(
                    ui,
                    "warning-filled",
                    if narrow { 10.0 } else { size::ICON_SM },
                    at,
                    c32(p.status_warning),
                );
                ui.ctx().accesskit_node_builder(resp.id, |n| {
                    n.set_description("A hotkey does not work".to_owned())
                });
            }
            if resp.clicked() {
                clicked = Some(*page);
                resp.request_focus();
            }
            if widgets::holds_focus(&resp) {
                focused = Some(*page);
                // The arrow keys move between pages here, not egui's focus.
                ui.memory_mut(|m| {
                    m.set_focus_lock_filter(
                        resp.id,
                        egui::EventFilter {
                            vertical_arrows: true,
                            ..Default::default()
                        },
                    )
                });
            }
            ids.push(resp.id);
        }
        if let Some(page) = clicked {
            self.go(ui.ctx(), page);
        }
        // The selected page drives the arrows: egui may have moved the focus
        // by the same key already, which must not count twice.
        if focused.is_some() {
            let key = ui.input(|i| {
                [Key::ArrowUp, Key::ArrowDown, Key::Home, Key::End]
                    .into_iter()
                    .find(|k| i.key_pressed(*k))
            });
            if let Some(k) = key {
                let next = self.page.after_key(k);
                self.go(ui.ctx(), next);
                let id = ids[next.index()];
                ui.memory_mut(|m| {
                    m.request_focus(id);
                    m.set_focus_lock_filter(
                        id,
                        egui::EventFilter {
                            vertical_arrows: true,
                            ..Default::default()
                        },
                    );
                });
            }
        }
    }

    fn dialogs(&mut self, ctx: &egui::Context, config: &mut Config, env: &Env) {
        if let Some(c) = self.confirm {
            let (title, body, primary) = match c {
                Confirm::Reset => (
                    "Reset every setting?".to_owned(),
                    "Switches, hotkeys and appearance go back to their defaults. Your app groups are kept.".to_owned(),
                    "Reset",
                ),
                Confirm::Delete(id) => {
                    let g = config.groups.iter().find(|g| g.id == id);
                    let name = g.map_or("this group".to_owned(), |g| g.name.clone());
                    let n = g.map_or(0, |g| g.entries.len());
                    (
                        format!("Delete {name}?"),
                        format!(
                            "The group and its {} are removed from DisplayWise. The apps stay installed.",
                            model::apps_text(n)
                        ),
                        "Delete",
                    )
                }
            };
            let r = widgets::dialog(
                ctx,
                "dw-confirm",
                &title,
                false,
                primary,
                "Cancel",
                false,
                |ui| {
                    ui.add(egui::Label::new(body).wrap());
                },
            );
            match r {
                DialogResult::Open => {}
                DialogResult::Secondary => self.confirm = None,
                DialogResult::Primary => {
                    self.confirm = None;
                    match c {
                        Confirm::Reset => {
                            *config = config.reset_settings();
                            self.hotkeys = HotkeyRows::new(config);
                            self.toast(
                                Severity::Success,
                                "Settings reset",
                                "Your app groups are kept.",
                            );
                        }
                        Confirm::Delete(id) => {
                            crate::groups::remove_group(&mut config.groups, id);
                        }
                    }
                    self.emit(Effect::ConfigChanged);
                }
            }
        }
        if self.editor.is_some() {
            pages::editor_dialog(self, ctx, config, env);
        }
        if let Some(mut text) = self.folder_edit.take() {
            let error = folder_error(&text);
            let r = widgets::dialog_with(
                ctx,
                "dw-folder",
                "Screenshot folder",
                false,
                "Save",
                error.is_none(),
                "Cancel",
                false,
                |ui| {
                    ui.add(
                        egui::Label::new(
                            "Type the folder for screenshots. Leave it empty for Pictures\\DisplayWise.",
                        )
                        .wrap(),
                    );
                    ui.add_space(space::SM);
                    widgets::text_box(
                        ui,
                        &mut text,
                        "Screenshot folder",
                        "Pictures\\DisplayWise",
                        error,
                        size::DIALOG_WIDTH - 2.0 * space::XL,
                    );
                },
            );
            match r {
                DialogResult::Open => self.folder_edit = Some(text),
                DialogResult::Secondary => {}
                DialogResult::Primary => {
                    config.panel.screenshot_dir = text.trim().to_owned();
                    self.emit(Effect::ConfigChanged);
                }
            }
        }
    }

    fn toast_layer(&mut self, ctx: &egui::Context) {
        let dt = ctx.input(|i| i.stable_dt).min(0.1) as f64;
        if self.toasts.is_empty() {
            return;
        }
        let mut close = None;
        let mut hovered = false;
        let items: Vec<Toast> = self.toasts.toasts().cloned().collect();
        egui::Area::new(Id::unique("dw-toasts"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::RIGHT_BOTTOM, vec2(-space::LG, -space::LG))
            .interactable(true)
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = space::SM;
                for (i, t) in items.iter().enumerate() {
                    if widgets::toast(ui, t).closed {
                        close = Some(i);
                    }
                }
                hovered = ui.ui_contains_pointer();
            });
        if let Some(i) = close {
            self.toasts.close(i);
        }
        self.toasts.tick(dt, hovered);
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
    }
}

/// The problem of a typed screenshot folder: it must be a full path.
pub fn folder_error(text: &str) -> Option<&'static str> {
    let t = text.trim();
    if t.is_empty() {
        return None;
    }
    let p = std::path::Path::new(t);
    if !p.is_absolute() {
        return Some("Type a full folder path, such as D:\\Screenshots.");
    }
    if t.chars()
        .any(|c| matches!(c, '<' | '>' | '"' | '|' | '?' | '*'))
    {
        return Some("A folder name cannot contain < > \" | ? or *.");
    }
    None
}
