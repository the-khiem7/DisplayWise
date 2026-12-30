//! The seven pages and the group editor dialog.

use super::model::{self, Effect, Env, Feature, GroupEditor, Page};
use super::parts::{self, card, divider, label, learn_more, link, row, section, Desc};
use super::{Confirm, SettingsUi};
use crate::config::{AccentChoice, Config, ThemeChoice};
use crate::ui::style::{corner, font, shadow, text};
use crate::ui::widgets::{self, Button, Severity};
use crate::ui::{c32, icons, mark};
use displaywise_platform::tokens::{elevation, radius, size, space, typography};
use eframe::egui::{
    self, pos2, vec2, Align, Color32, CornerRadius, Layout, Margin, Rect, Role, Sense, Stroke,
    StrokeKind, Ui, WidgetInfo,
};

pub fn show(s: &mut SettingsUi, ui: &mut Ui, config: &mut Config, env: &Env) {
    match s.page {
        Page::General => general(s, ui, config, env),
        Page::Switcher => switcher(s, ui, config),
        Page::Cursor => cursor(s, ui, config, env),
        Page::Hotkeys => hotkeys(s, ui, config, env),
        Page::QuickPanel => quick_panel(s, ui, config, env),
        Page::AppGroups => app_groups(s, ui, config, env),
        Page::About => about(s, ui, env),
    }
}

fn changed(s: &mut SettingsUi, yes: bool) {
    if yes {
        s.emit(Effect::ConfigChanged);
    }
}

// ---------------------------------------------------------------------------

fn general(s: &mut SettingsUi, ui: &mut Ui, config: &mut Config, env: &Env) {
    parts::page_title(ui, "General", None);
    if env.autostart.is_none() {
        widgets::info_bar(
            ui,
            Severity::Warning,
            "Start with Windows could not be read.",
            "The switch stays off until DisplayWise can read it.",
            None,
            false,
        );
        ui.add_space(space::SM);
    }
    card(ui, "Startup", |ui| {
        let mut on = env.autostart.unwrap_or(false);
        let r = row(
            ui,
            Some("launch"),
            "Start with Windows",
            Desc::Text("DisplayWise starts in the tray when you sign in."),
            120.0,
            env.autostart.is_some(),
            |ui| widgets::toggle(ui, &mut on, "Start with Windows", env.autostart.is_some()),
        );
        if r.changed() {
            s.emit(Effect::SetAutostart(on));
        }
    });
    section(ui, "Appearance");
    card(ui, "Appearance", |ui| {
        let r = row(
            ui,
            Some("display"),
            "Theme",
            Desc::Text("Light, dark, or the same as Windows."),
            170.0,
            true,
            |ui| {
                parts::combo(
                    ui,
                    "dw-theme",
                    &mut config.appearance.theme,
                    &[
                        (ThemeChoice::System, "Follow Windows".into()),
                        (ThemeChoice::Light, "Light".into()),
                        (ThemeChoice::Dark, "Dark".into()),
                    ],
                    130.0,
                )
            },
        );
        changed(s, r.changed());
        divider(ui);
        let r = row(
            ui,
            Some("layout"),
            "Accent colour",
            Desc::Text("The drag panel keeps the DisplayWise teal."),
            170.0,
            true,
            |ui| {
                parts::combo(
                    ui,
                    "dw-accent",
                    &mut config.appearance.accent,
                    &[
                        (AccentChoice::System, "Windows accent".into()),
                        (AccentChoice::Brand, "DisplayWise teal".into()),
                    ],
                    130.0,
                )
            },
        );
        changed(s, r.changed());
    });
    section(ui, "Settings file");
    card(ui, "Settings file", |ui| {
        let r = row(
            ui,
            Some("folder"),
            "Configuration folder",
            Desc::Text(&env.config_folder),
            150.0,
            true,
            |ui| {
                Button::secondary("Open folder")
                    .with_icon("folder")
                    .show(ui)
            },
        );
        if r.clicked() {
            s.emit(Effect::OpenConfigFolder);
        }
        divider(ui);
        let r = row(
            ui,
            Some("delete"),
            "Reset to defaults",
            Desc::Text("Puts every setting back to its default value."),
            120.0,
            true,
            |ui| Button::secondary("Reset...").show(ui),
        );
        if r.clicked() {
            s.confirm = Some(Confirm::Reset);
        }
    });
}

// ---------------------------------------------------------------------------

/// The small picture of the drag panel: two display buttons over three
/// layout boxes, in the brand colours the drag panel keeps.
fn panel_picture(ui: &mut Ui, size_pt: egui::Vec2) {
    let p = parts::palette(ui);
    let t = widgets::theme(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(size_pt, Sense::hover());
    resp.widget_info(|| {
        WidgetInfo::labeled(
            Role::Image,
            true,
            "The panel: a button per display over boxes for the layouts",
        )
    });
    let painter = ui.painter();
    painter.rect_filled(rect, corner(radius::LG), c32(p.surface_soft));
    let sh = shadow(&t, &elevation::LEVEL_2);
    let card = |r: Rect| {
        painter.add(sh.as_shape(r, corner(radius::XL)));
        painter.rect(
            r,
            corner(radius::XL),
            c32(p.surface_card),
            Stroke::new(size::STROKE, c32(p.stroke_card)),
            StrokeKind::Inside,
        );
    };
    let c = rect.center();
    let top = Rect::from_center_size(pos2(c.x - 18.0, rect.top() + 34.0), vec2(232.0, 66.0));
    let bottom = Rect::from_center_size(pos2(c.x, rect.top() + 108.0), vec2(296.0, 66.0));
    card(top);
    card(bottom);
    let b1 = Rect::from_min_size(top.min + vec2(6.0, 6.0), vec2(106.0, 54.0));
    let b2 = Rect::from_min_size(top.min + vec2(120.0, 6.0), vec2(106.0, 54.0));
    painter.rect_filled(b1, corner(radius::PANEL_BUTTON), c32(p.brand_default));
    painter.rect(
        b2,
        corner(radius::PANEL_BUTTON),
        c32(p.box_fill),
        Stroke::new(size::STROKE, c32(p.box_line)),
        StrokeKind::Inside,
    );
    for (b, n, fg) in [(b1, "1", p.brand_on), (b2, "2", p.text_primary)] {
        let ir = Rect::from_center_size(b.center() - vec2(14.0, 0.0), vec2(22.0, 15.0));
        painter.rect_stroke(
            ir,
            corner(radius::PANEL_ICON),
            Stroke::new(1.5, c32(fg)),
            StrokeKind::Inside,
        );
        let g = painter.layout_no_wrap(n.to_owned(), font(&typography::SUBTITLE), c32(fg));
        painter.galley(
            pos2(b.center().x + 4.0, b.center().y - g.size().y / 2.0),
            g,
            Color32::PLACEHOLDER,
        );
    }
    let line = Stroke::new(size::STROKE, c32(p.box_line));
    for i in 0..3 {
        let b = Rect::from_min_size(
            bottom.min + vec2(6.0 + i as f32 * 96.0, 6.0),
            vec2(90.0, 54.0),
        );
        painter.rect(
            b,
            corner(radius::PANEL_BOX),
            c32(p.box_fill),
            line,
            StrokeKind::Inside,
        );
        match i {
            0 => {
                let q =
                    Rect::from_min_max(pos2(b.center().x, b.top()), pos2(b.right(), b.center().y));
                painter.rect_filled(
                    q,
                    CornerRadius {
                        ne: radius::PANEL_BOX as u8,
                        ..CornerRadius::ZERO
                    },
                    c32(p.brand_default),
                );
                painter.vline(b.center().x, b.y_range(), line);
                painter.hline(b.x_range(), b.center().y, line);
                icons::paint(
                    ui,
                    "cursor-free",
                    size::ICON,
                    q.center() + vec2(3.0, 4.0),
                    c32(p.text_primary),
                );
            }
            1 => {
                painter.vline(b.center().x, b.y_range(), line);
            }
            _ => {
                painter.hline(b.x_range(), b.center().y, line);
            }
        }
    }
}

fn switcher(s: &mut SettingsUi, ui: &mut Ui, config: &mut Config) {
    let p = parts::palette(ui);
    parts::page_title(ui, "Window switcher", None);
    let t = widgets::theme(ui.ctx());
    egui::Frame::new()
        .fill(c32(p.surface_card))
        .stroke(Stroke::new(size::STROKE, c32(p.stroke_card)))
        .corner_radius(corner(radius::LG))
        .inner_margin(Margin::same(space::LG as i8))
        .shadow(shadow(&t, &elevation::LEVEL_1))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = space::XL;
                let pic_w = (ui.available_width() * 0.58).clamp(240.0, 328.0);
                panel_picture(ui, vec2(pic_w, 170.0));
                ui.vertical(|ui| {
                    ui.add_space(space::SM);
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new("Place a window while you drag it")
                                .text_style(egui::TextStyle::Name(text::BODY_STRONG.into()))
                                .color(c32(p.text_primary)),
                        )
                        .wrap(),
                    );
                    ui.add_space(space::XS);
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(
                                "Drop a window on a box to place it in one of eight layouts. With two or more displays the panel also has a button per display.",
                            )
                            .text_style(egui::TextStyle::Name(text::CAPTION.into()))
                            .color(c32(p.text_secondary)),
                        )
                        .wrap(),
                    );
                    ui.add_space(space::SM);
                    let before = config.switcher.enabled;
                    widgets::toggle(ui, &mut config.switcher.enabled, "Layout panel while dragging", true);
                    changed(s, config.switcher.enabled != before);
                });
            });
        });
    learn_more(
        ui,
        &mut s.help_open,
        "switcher",
        "The panel shows when a window's title bar is dragged. The four quarters, the left and right halves and the top and bottom halves are the eight layouts; the display buttons move the window to another display at the same layout. Touch dragging is not covered.",
    );
    section(ui, "Snap layouts");
    if parts::info_bar_action_below(
        ui,
        Severity::Info,
        "Windows may show its own snap bar too.",
        "Windows can show its snap layouts bar at the top of the screen when you drag a window. DisplayWise never changes that setting.",
        crate::snap_note::OPEN_BUTTON,
        Some("open-external"),
    ) {
        s.emit(Effect::OpenMultitasking);
    }
    learn_more(ui, &mut s.help_open, "snap", crate::snap_note::SNAP_NOTE);
}

// ---------------------------------------------------------------------------

/// A row with the hotkey as keycaps and a link to the Hotkeys page.
fn hotkey_link_row(s: &mut SettingsUi, ui: &mut Ui, value: &str, enabled: bool) {
    let mut go = false;
    row(
        ui,
        Some("keyboard"),
        "Hotkey",
        Desc::None,
        260.0,
        enabled,
        |ui| {
            let r = link(ui, "Change in Hotkeys", None);
            go = r.clicked();
            parts::keycaps_rtl(ui, value);
            r
        },
    );
    if go {
        s.go(ui.ctx(), Page::Hotkeys);
    }
}

fn cursor(s: &mut SettingsUi, ui: &mut Ui, config: &mut Config, env: &Env) {
    parts::page_title(ui, "Cursor", None);
    let info = &env.cursor;
    let lock_on = config.cursor.lock_enabled;
    section_first(ui, "Cursor lock");
    card(ui, "Cursor lock", |ui| {
        let before = config.cursor.lock_enabled;
        row(
            ui,
            Some("cursor-lock"),
            "Cursor lock",
            Desc::Text(
                "Keeps the cursor on one display. Use the hotkey, the quick panel or the tray.",
            ),
            88.0,
            true,
            |ui| widgets::toggle(ui, &mut config.cursor.lock_enabled, "Cursor lock", true),
        );
        changed(s, config.cursor.lock_enabled != before);
        divider(ui);
        let locked = info.locked();
        let state = model::lock_text(info, &env.displays);
        let r = row(
            ui,
            None,
            "Lock now",
            Desc::Pill(
                if locked {
                    "cursor-lock-filled"
                } else {
                    "cursor-free"
                },
                &state,
            ),
            160.0,
            lock_on,
            |ui| {
                Button::secondary(if locked { "Release now" } else { "Lock now" })
                    .with_icon(if locked { "cursor-free" } else { "cursor-lock" })
                    .show(ui)
            },
        );
        if r.clicked() {
            s.emit(Effect::ToggleLock);
        }
        divider(ui);
        hotkey_link_row(s, ui, &config.hotkeys.lock_cursor.clone(), lock_on);
    });
    if !info.lock_error.is_empty() {
        ui.add_space(space::SM);
        widgets::info_bar(
            ui,
            Severity::Error,
            "The lock did not work.",
            &info.lock_error,
            None,
            false,
        );
    }
    learn_more(
        ui,
        &mut s.help_open,
        "lock",
        "While the lock is on, the cursor stops at the edges of its display. Signing out, locking the PC or turning the lock off here releases it.",
    );
    section(ui, "Find the cursor");
    card(ui, "Find the cursor", |ui| {
        let before = config.cursor.clone();
        row(
            ui,
            Some("cursor-shake"),
            "Show a ring around the cursor after a shake",
            Desc::Text("Helps you find the cursor on a large or second display."),
            120.0,
            true,
            |ui| {
                widgets::toggle(
                    ui,
                    &mut config.cursor.shake_enabled,
                    "Show a ring around the cursor after a shake",
                    true,
                )
            },
        );
        divider(ui);
        let on = config.cursor.shake_enabled;
        row(
            ui,
            None,
            "Shake sensitivity",
            Desc::Text("Higher finds a smaller shake."),
            240.0,
            on,
            |ui| {
                ui.spacing_mut().slider_width = 192.0;
                let p = parts::palette(ui);
                ui.visuals_mut().selection.bg_fill = c32(p.accent_default);
                let wv = &mut ui.visuals_mut().widgets;
                for w in [&mut wv.inactive, &mut wv.hovered, &mut wv.active] {
                    w.fg_stroke = Stroke::new(size::STROKE, c32(p.accent_default));
                }
                let r = ui.add(
                    egui::Slider::new(
                        &mut config.cursor.shake_sensitivity,
                        displaywise_platform::shake::SENSITIVITY_MIN
                            ..=displaywise_platform::shake::SENSITIVITY_MAX,
                    )
                    .show_value(false)
                    .handle_shape(egui::style::HandleShape::Circle),
                );
                label(
                    ui,
                    &config.cursor.sensitivity().to_string(),
                    text::CAPTION,
                    c32(p.text_secondary),
                );
                r
            },
        );
        changed(s, config.cursor != before);
    });
}

/// A section header right under the page title (no extra space above).
fn section_first(ui: &mut Ui, title: &str) {
    let p = parts::palette(ui);
    ui.add_space(-space::SM);
    label(ui, title, text::BODY_STRONG, c32(p.text_primary));
    ui.add_space(space::XXS);
}

// ---------------------------------------------------------------------------

fn hotkey_row(s: &mut SettingsUi, ui: &mut Ui, f: Feature, config: &mut Config, env: &Env) {
    let p = parts::palette(ui);
    let error = s.hotkeys.error(f, config, env);
    let refused = error.is_some() && s.hotkeys.captures[f as usize].error.is_none();
    let others_owned = f.others(config);
    let others: Vec<(&str, &str)> = others_owned.iter().map(|(n, v)| (*n, v.as_str())).collect();
    let width = ui.available_width();
    let err_h = if error.is_some() { 18.0 } else { 0.0 };
    let (rect, _) = ui.allocate_exact_size(vec2(width, size::ROW_TALL + err_h), Sense::hover());
    let slot = size::ICON + space::MD;
    let main = Rect::from_min_size(rect.min, vec2(width, size::ROW_TALL));
    icons::paint(
        ui,
        f.icon(),
        size::ICON,
        pos2(rect.left() + size::ICON / 2.0, main.center().y),
        c32(p.text_secondary),
    );
    let text_w = width - slot - 240.0 - space::MD;
    let tg = ui.painter().layout(
        f.title().to_owned(),
        font(&typography::BODY_STRONG),
        c32(p.text_primary),
        text_w,
    );
    let dg = ui.painter().layout(
        f.description().to_owned(),
        font(&typography::CAPTION),
        c32(p.text_secondary),
        text_w,
    );
    let top = main.center().y - (tg.size().y + dg.size().y) / 2.0;
    let th = tg.size().y;
    ui.painter()
        .galley(pos2(rect.left() + slot, top), tg, Color32::PLACEHOLDER);
    ui.painter()
        .galley(pos2(rect.left() + slot, top + th), dg, Color32::PLACEHOLDER);
    let box_rect = Rect::from_min_max(
        pos2(
            main.right() - 240.0,
            main.center().y - size::CONTROL / 2.0 - err_h / 2.0,
        ),
        pos2(
            main.right(),
            main.center().y + size::CONTROL / 2.0 - err_h / 2.0,
        ),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(box_rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    let (resp, event) = widgets::hotkey_capture_box(
        &mut child,
        s.hotkeys.capture(f),
        f.name(),
        &others,
        true,
        refused,
    );
    ui.ctx()
        .accesskit_node_builder(resp.id, |n| n.set_label(format!("{} hotkey", f.title())));
    if s.hotkeys.apply(f, &event, config) {
        s.emit(Effect::ConfigChanged);
    }
    if let Some(e) = &error {
        let mut line = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(Rect::from_min_max(
                    pos2(rect.left() + slot, box_rect.bottom() + space::XXS),
                    pos2(rect.right(), rect.bottom()),
                ))
                .layout(Layout::right_to_left(Align::Min)),
        );
        line.with_layout(Layout::left_to_right(Align::Center), |ui| {
            // right aligned: measure first
            let g = ui.painter().layout_no_wrap(
                e.clone(),
                font(&typography::CAPTION),
                Color32::PLACEHOLDER,
            );
            let w = g.size().x + size::ICON_SM + space::XS;
            ui.add_space((ui.available_width() - w).max(0.0));
            widgets::error_line(ui, e);
        });
    }
}

fn hotkeys(s: &mut SettingsUi, ui: &mut Ui, config: &mut Config, env: &Env) {
    let p = parts::palette(ui);
    parts::page_title(ui, "Hotkeys", None);
    if s.hotkeys.any_problem(config, env) {
        widgets::info_bar(
            ui,
            Severity::Warning,
            "A hotkey does not work.",
            "Pick another combination for the row marked below.",
            None,
            false,
        );
        ui.add_space(space::SM);
    }
    card(ui, "Hotkeys", |ui| {
        hotkey_row(s, ui, Feature::QuickPanel, config, env);
        divider(ui);
        hotkey_row(s, ui, Feature::LockCursor, config, env);
    });
    ui.add_space(space::MD);
    let (rect, _) =
        ui.allocate_exact_size(vec2(ui.available_width(), size::CONTROL), Sense::hover());
    let g = ui.painter().layout_no_wrap(
        "Esc cancels a change. Backspace clears a hotkey.".to_owned(),
        font(&typography::CAPTION),
        c32(p.text_secondary),
    );
    ui.painter().galley(
        pos2(rect.left(), rect.center().y - g.size().y / 2.0),
        g,
        Color32::PLACEHOLDER,
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::right_to_left(Align::Center)),
    );
    if Button::secondary("Restore default hotkeys")
        .show(&mut child)
        .clicked()
        && s.hotkeys.restore_defaults(config)
    {
        s.emit(Effect::ConfigChanged);
    }
    learn_more(
        ui,
        &mut s.help_open,
        "hotkeys",
        "Hotkeys work in every app. A combination needs Ctrl, Alt or Shift unless it is a function key. Windows refuses a combination another app already holds; the row then says so.",
    );
}

// ---------------------------------------------------------------------------

fn display_picker(ui: &mut Ui, config: &mut Config, env: &Env, enabled: bool) -> bool {
    let p = parts::palette(ui);
    let selected = model::dock_selected(&env.displays, &config.panel.display);
    let missing = !config.panel.display.is_empty() && selected.is_none();
    let numbers = model::display_numbers(&env.displays);
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = space::SM;
        for (i, d) in env.displays.iter().enumerate() {
            let number = numbers[i];
            let h = 84.0f32;
            let w = (h * d.width as f32 / d.height.max(1) as f32).clamp(96.0, 150.0);
            let sense = if enabled {
                Sense::click()
            } else {
                Sense::hover()
            };
            let (r, resp) = ui.allocate_exact_size(vec2(w, h), sense);
            let is_sel = selected == Some(i);
            let name = format!(
                "Display {}{}",
                number,
                if d.primary { ", primary" } else { "" }
            );
            resp.widget_info(|| WidgetInfo::selected(Role::RadioButton, enabled, is_sel, &name));
            let st = widgets::Interact::of(&resp);
            let (fill, stroke) = if !enabled {
                (
                    p.control_fill_disabled,
                    Stroke::new(size::STROKE, c32(p.stroke_control)),
                )
            } else if is_sel {
                (p.accent_soft, Stroke::new(2.0, c32(p.accent_default)))
            } else {
                (
                    match st {
                        widgets::Interact::Rest => p.control_fill,
                        widgets::Interact::Hover => p.control_fill_hover,
                        widgets::Interact::Pressed => p.control_fill_pressed,
                    },
                    Stroke::new(size::STROKE, c32(p.stroke_control)),
                )
            };
            parts::boxed(ui, r, radius::MD, c32(fill), stroke);
            let fg = if enabled {
                p.text_primary
            } else {
                p.text_disabled
            };
            let g = ui.painter().layout_no_wrap(
                number.to_string(),
                font(&typography::SUBTITLE),
                c32(fg),
            );
            ui.painter().galley(
                r.center() - g.size() / 2.0 - vec2(0.0, 6.0),
                g,
                Color32::PLACEHOLDER,
            );
            let cap = if d.primary { "Primary" } else { "" };
            if !cap.is_empty() {
                let g = ui.painter().layout_no_wrap(
                    cap.to_owned(),
                    font(&typography::CAPTION),
                    c32(p.text_secondary),
                );
                ui.painter().galley(
                    pos2(r.center().x - g.size().x / 2.0, r.bottom() - 24.0),
                    g,
                    Color32::PLACEHOLDER,
                );
            }
            if widgets::holds_focus(&resp) && widgets::keyboard_mode(ui.ctx()) {
                widgets::focus_ring(ui, r, radius::MD);
            }
            if resp.clicked() {
                let want = if d.primary {
                    String::new()
                } else {
                    d.name.clone()
                };
                if config.panel.display != want {
                    config.panel.display = want;
                    changed = true;
                }
            }
        }
        if missing {
            let (r, resp) = ui.allocate_exact_size(vec2(120.0, 68.0), Sense::hover());
            let short = model::short_device(&config.panel.display).to_owned();
            resp.widget_info(|| {
                WidgetInfo::selected(
                    Role::RadioButton,
                    false,
                    true,
                    format!("{short}, not connected"),
                )
            });
            parts::dashed_rect(ui, r.shrink(1.0), c32(p.accent_default));
            let g = ui.painter().layout_no_wrap(
                short,
                font(&typography::CAPTION),
                c32(p.text_secondary),
            );
            ui.painter()
                .galley(r.center() - g.size() / 2.0, g, Color32::PLACEHOLDER);
        }
    });
    changed
}

fn quick_panel(s: &mut SettingsUi, ui: &mut Ui, config: &mut Config, env: &Env) {
    let p = parts::palette(ui);
    parts::page_title(ui, "Quick panel", None);
    let on = config.panel.enabled;
    card(ui, "Quick panel", |ui| {
        let before = config.panel.enabled;
        row(
            ui,
            Some("display"),
            "Quick panel",
            Desc::Text("Opens from the tray and the hotkey."),
            88.0,
            true,
            |ui| widgets::toggle(ui, &mut config.panel.enabled, "Quick panel", true),
        );
        changed(s, config.panel.enabled != before);
        divider(ui);
        // The dock picker: title and line on the left, display boxes on the right.
        ui.add_space(space::MD);
        let missing = !config.panel.display.is_empty()
            && model::dock_selected(&env.displays, &config.panel.display).is_none();
        ui.horizontal_top(|ui| {
            let (ir, _) = ui.allocate_exact_size(vec2(size::ICON, size::ICON), Sense::hover());
            icons::paint(
                ui,
                "display",
                size::ICON,
                ir.center(),
                c32(if on {
                    p.text_secondary
                } else {
                    p.text_disabled
                }),
            );
            ui.add_space(space::MD - ui.spacing().item_spacing.x);
            ui.vertical(|ui| {
                ui.set_width(140.0);
                ui.spacing_mut().item_spacing.y = 0.0;
                let tc = if on { p.text_primary } else { p.text_disabled };
                label(ui, "Dock on display", text::BODY_STRONG, c32(tc));
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(
                            "The panel opens in the bottom right corner of this display.",
                        )
                        .text_style(egui::TextStyle::Name(text::CAPTION.into()))
                        .color(c32(if on {
                            p.text_secondary
                        } else {
                            p.text_disabled
                        })),
                    )
                    .wrap(),
                );
                if env.displays.len() > 1 {
                    ui.add_space(space::XS);
                    if link(ui, "Identify displays", Some("display")).clicked() {
                        s.emit(Effect::IdentifyDisplays);
                    }
                }
            });
            ui.add_space(space::MD);
            let r = ui.scope(|ui| display_picker(ui, config, env, on)).inner;
            changed(s, r);
        });
        if missing {
            ui.add_space(space::SM);
            let (line, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::hover());
            let mut line_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(line)
                    .layout(Layout::right_to_left(Align::Center)),
            );
            line_ui.scope(|ui| {
                ui.spacing_mut().item_spacing.x = space::XS;
                label(
                    ui,
                    "The saved display is not connected. The panel opens on the primary display.",
                    text::CAPTION,
                    c32(p.status_warning),
                );
                let (ir, _) =
                    ui.allocate_exact_size(vec2(size::ICON_SM, size::ICON_SM), Sense::hover());
                icons::paint(
                    ui,
                    "warning-filled",
                    size::ICON_SM,
                    ir.center(),
                    c32(p.status_warning),
                );
            });
        }
        ui.add_space(space::MD);
    });
    ui.add_space(space::SM);
    card(ui, "Screenshots and hotkey", |ui| {
        let mut open = false;
        let r = row(
            ui,
            Some("folder"),
            "Screenshot folder",
            Desc::Text(&env.screenshot_folder),
            220.0,
            on,
            |ui| {
                open = Button::subtle("Open")
                    .with_icon("folder")
                    .show(ui)
                    .clicked();
                Button::secondary("Change...").show(ui)
            },
        );
        if r.clicked() {
            s.folder_edit = Some(config.panel.screenshot_dir.clone());
        }
        if open {
            s.emit(Effect::OpenScreenshotFolder);
        }
        divider(ui);
        hotkey_link_row(s, ui, &config.hotkeys.quick_panel.clone(), on);
    });
    ui.add_space(space::MD);
    if Button::primary("Open the panel now")
        .enabled(on)
        .show(ui)
        .clicked()
    {
        s.emit(Effect::OpenPanel);
    }
}

// ---------------------------------------------------------------------------

fn group_card(s: &mut SettingsUi, ui: &mut Ui, g: &crate::groups::Group, env: &Env) {
    let p = parts::palette(ui);
    let run = env.run.as_ref().filter(|r| r.group_id == g.id);
    let running = env.run.as_ref().is_some_and(|r| !r.done);
    let this_running = run.is_some_and(|r| !r.done);
    card(ui, &g.name, |ui| {
        let mut launch = false;
        let mut edit = false;
        let mut delete = false;
        row(
            ui,
            Some("app-group"),
            &g.name,
            Desc::Text(&model::apps_text(g.entries.len())),
            220.0,
            true,
            |ui| {
                delete = Button::icon("delete", format!("Delete {}", g.name))
                    .show(ui)
                    .clicked();
                edit = Button::icon("edit", format!("Edit {}", g.name))
                    .enabled(!running)
                    .show(ui)
                    .clicked();
                let r = Button::secondary("Launch")
                    .with_icon("launch")
                    .busy(this_running)
                    .enabled(!running && !g.entries.is_empty())
                    .show(ui);
                launch = r.clicked();
                r
            },
        );
        if launch {
            s.emit(Effect::Launch(g.id));
        }
        if edit {
            s.editor = Some(GroupEditor::edit(g));
        }
        if delete {
            s.confirm = Some(Confirm::Delete(g.id));
        }
        if let Some(run) = run {
            // The result list on a soft band across the card.
            let top = ui.cursor().top();
            let left = ui.max_rect().left() - space::LG + size::STROKE;
            let right = ui.max_rect().right() + space::LG - size::STROKE;
            let h = space::SM * 2.0 + 18.0 + run.entry_names.len() as f32 * 24.0;
            let band = Rect::from_min_max(pos2(left, top), pos2(right, top + h));
            ui.painter().rect_filled(
                band,
                CornerRadius {
                    sw: (radius::LG - 1.0) as u8,
                    se: (radius::LG - 1.0) as u8,
                    ..CornerRadius::ZERO
                },
                c32(p.surface_soft),
            );
            ui.painter().hline(
                band.x_range(),
                band.top(),
                Stroke::new(size::STROKE, c32(p.stroke_divider)),
            );
            ui.add_space(space::SM);
            let r = label(
                ui,
                &model::launch_summary(run),
                text::CAPTION,
                c32(p.text_secondary),
            );
            ui.ctx()
                .accesskit_node_builder(r.id, |n| n.set_role(Role::Status));
            for (name, result) in run.entry_names.iter().zip(&run.results) {
                let (rr, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
                let (words, bad) = model::result_text(result.as_ref());
                let c = rr.left_center() + vec2(size::ICON_SM / 2.0, 0.0);
                match result {
                    None => {
                        widgets::progress_ring(
                            &mut ui.new_child(
                                egui::UiBuilder::new()
                                    .max_rect(Rect::from_center_size(c, vec2(16.0, 16.0))),
                            ),
                            size::PROGRESS_SM,
                            None,
                            name,
                        );
                    }
                    Some(_) => icons::paint(
                        ui,
                        if bad { "error-filled" } else { "check-filled" },
                        size::ICON_SM,
                        c,
                        c32(if bad {
                            p.status_error
                        } else {
                            p.status_success
                        }),
                    ),
                }
                let ng = ui.painter().layout_no_wrap(
                    name.clone(),
                    font(&typography::CAPTION),
                    c32(p.text_primary),
                );
                ui.painter().galley(
                    pos2(
                        rr.left() + size::ICON_SM + space::SM,
                        rr.center().y - ng.size().y / 2.0,
                    ),
                    ng,
                    Color32::PLACEHOLDER,
                );
                let wg = ui.painter().layout_no_wrap(
                    words.to_owned(),
                    font(&typography::CAPTION),
                    c32(if bad {
                        p.status_error
                    } else {
                        p.text_secondary
                    }),
                );
                ui.painter().galley(
                    pos2(rr.right() - wg.size().x, rr.center().y - wg.size().y / 2.0),
                    wg,
                    Color32::PLACEHOLDER,
                );
            }
            ui.add_space(space::SM);
        }
    });
}

fn app_groups(s: &mut SettingsUi, ui: &mut Ui, config: &mut Config, env: &Env) {
    let has = !config.groups.is_empty();
    if parts::page_title(ui, "App groups", has.then_some(("add", "New group"))) {
        s.emit(Effect::NewGroup);
    }
    if !has {
        card(ui, "App groups", |ui| {
            ui.add_space(space::XL);
            if let Some(r) = widgets::empty_state(
                ui,
                "app-group",
                "No app groups yet",
                "A group starts several apps and puts each window back where it was.",
                Some("New group"),
            ) {
                if r.clicked() {
                    s.emit(Effect::NewGroup);
                }
            }
            ui.add_space(space::LG);
        });
    }
    let groups = config.groups.clone();
    for (i, g) in groups.iter().enumerate() {
        if i > 0 {
            ui.add_space(space::SM);
        }
        group_card(s, ui, g, env);
    }
    section(ui, "Launch");
    card(ui, "Launch", |ui| {
        let current = config.app_groups.launch_timeout_secs;
        let choices: Vec<(u32, String)> = model::wait_choices(current)
            .into_iter()
            .map(|v| (v, format!("{v} seconds")))
            .collect();
        let r = row(
            ui,
            Some("clock"),
            "Wait for each window",
            Desc::Text("How long a launch waits for an app to open its window."),
            170.0,
            true,
            |ui| {
                parts::combo(
                    ui,
                    "dw-wait",
                    &mut config.app_groups.launch_timeout_secs,
                    &choices,
                    120.0,
                )
            },
        );
        changed(s, r.changed());
    });
}

// ---------------------------------------------------------------------------

fn about(s: &mut SettingsUi, ui: &mut Ui, env: &Env) {
    let p = parts::palette(ui);
    let t = widgets::theme(ui.ctx());
    parts::page_title(ui, "About", None);
    let mut releases = false;
    egui::Frame::new()
        .fill(c32(p.surface_card))
        .stroke(Stroke::new(size::STROKE, c32(p.stroke_card)))
        .corner_radius(corner(radius::LG))
        .inner_margin(Margin::same(space::XL as i8))
        .shadow(shadow(&t, &elevation::LEVEL_1))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = space::XL;
                let (mr, _) = ui.allocate_exact_size(vec2(size::ICON_XL, size::ICON_XL), Sense::hover());
                mark::paint(ui, mr);
                ui.vertical(|ui| {
                    ui.set_max_width((ui.available_width() - 150.0).max(160.0));
                    ui.spacing_mut().item_spacing.y = space::XXS;
                    label(ui, "DisplayWise", text::SUBTITLE, c32(p.text_primary));
                    ui.label(egui::RichText::new(format!("Version {}", env.version)).color(c32(p.text_secondary)));
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new("Window layouts, cursor lock and quick actions for several displays.")
                                .text_style(egui::TextStyle::Name(text::CAPTION.into()))
                                .color(c32(p.text_secondary)),
                        )
                        .wrap(),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    releases = Button::primary("Releases").with_icon("open-external").show(ui).clicked();
                });
            });
        });
    if releases {
        s.emit(Effect::OpenUrl(model::RELEASES_URL));
    }
    ui.add_space(space::SM);
    widgets::info_bar(
        ui,
        Severity::Info,
        "No network calls.",
        "DisplayWise never connects to the internet. The links on this page open in your browser.",
        None,
        false,
    );
    ui.add_space(space::SM);
    card(ui, "Licence and source", |ui| {
        let r = row(
            ui,
            Some("info"),
            "Licence",
            Desc::Text(model::LICENCE_NAME),
            200.0,
            true,
            |ui| link(ui, "Read the licence", Some("open-external")),
        );
        if r.clicked() {
            s.emit(Effect::OpenUrl(model::LICENCE_URL));
        }
        divider(ui);
        let r = row(
            ui,
            Some("general"),
            "Source code",
            Desc::Text(model::SOURCE_TEXT),
            200.0,
            true,
            |ui| link(ui, "Open", Some("open-external")),
        );
        if r.clicked() {
            s.emit(Effect::OpenUrl(model::SOURCE_URL));
        }
    });
}

// ---------------------------------------------------------------------------

pub fn editor_dialog(s: &mut SettingsUi, ctx: &egui::Context, config: &mut Config, env: &Env) {
    let Some(mut ed) = s.editor.take() else {
        return;
    };
    let p = widgets::theme(ctx).palette;
    let displays = &env.displays;
    let can = ed.can_save(&config.groups, displays);
    let title = ed.title();
    let primary = ed.primary_label(displays);
    // An empty name is reported after a try; a taken name at once.
    let name_error = match ed.name_error(&config.groups) {
        Some(e) if ed.name_touched || !ed.name.trim().is_empty() => Some(e),
        _ => None,
    };
    let inner_w = size::DIALOG_WIDTH_WIDE - 2.0 * space::XL;
    let mut set: Option<(usize, usize)> = None;
    let mut remove = None;
    let (mut refresh, mut identify) = (false, false);
    let r = widgets::dialog_with(
        ctx,
        "dw-group-editor",
        title,
        true,
        &primary,
        can,
        "Cancel",
        false,
        |ui| {
            ui.spacing_mut().item_spacing.y = space::XS;
            label(ui, "Name", text::BODY_STRONG, c32(p.text_primary));
            let before = ed.name.clone();
            widgets::text_box(ui, &mut ed.name, "Name", "Code", name_error, inner_w);
            if ed.name != before {
                ed.name_touched = true;
            }
            if ed.mode == model::EditorMode::New {
                ui.add_space(space::MD);
                ui.horizontal(|ui| {
                    label(
                        ui,
                        "Windows to save",
                        text::BODY_STRONG,
                        c32(p.text_primary),
                    );
                    let any = !ed.windows.is_empty();
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        if !any {
                            return;
                        }
                        if link(ui, "Select none", None).clicked() {
                            ed.windows.iter_mut().for_each(|w| w.1 = false);
                        }
                        if link(ui, "Select all", None).clicked() {
                            ed.windows.iter_mut().for_each(|w| w.1 = true);
                        }
                    });
                });
                // the empty state is taller than the list, which scrolls
                let list_h = if ed.windows.is_empty() { 240.0 } else { 160.0 };
                list_frame(ui, &p, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("dw-editor-windows")
                        .max_height(list_h)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            if ed.windows.is_empty() {
                                let r = widgets::empty_state_with(
                                    ui,
                                    "window",
                                    "No open windows can be saved",
                                    "Open the apps you want in the group, then refresh.",
                                    Some("Refresh"),
                                    widgets::ButtonKind::Secondary,
                                );
                                if r.is_some_and(|r| r.clicked()) {
                                    refresh = true;
                                }
                            }
                            for (w, on) in ed.windows.iter_mut() {
                                ui.horizontal(|ui| {
                                    ui.set_min_height(40.0);
                                    parts::check_box(ui, on, &w.title);
                                    let (ir, _) = ui.allocate_exact_size(
                                        vec2(size::ICON_SM, size::ICON_SM),
                                        Sense::hover(),
                                    );
                                    icons::paint(
                                        ui,
                                        "window",
                                        size::ICON_SM,
                                        ir.center(),
                                        c32(p.text_secondary),
                                    );
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 0.0;
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(&w.title)
                                                    .text_style(egui::TextStyle::Name(
                                                        text::BODY_STRONG.into(),
                                                    ))
                                                    .color(c32(p.text_primary)),
                                            )
                                            .truncate(),
                                        );
                                        label(
                                            ui,
                                            &w.exe_name_lower().unwrap_or_default(),
                                            text::CAPTION,
                                            c32(p.text_secondary),
                                        );
                                    });
                                });
                            }
                        });
                });
                if ed.hidden > 0 {
                    label(
                        ui,
                        &format!(
                            "{} open window{} not listed: {} program cannot be read.",
                            ed.hidden,
                            if ed.hidden == 1 { " is" } else { "s are" },
                            if ed.hidden == 1 { "its" } else { "their" }
                        ),
                        text::CAPTION,
                        c32(p.text_secondary),
                    );
                }
            }
            ui.add_space(space::MD);
            ui.horizontal(|ui| {
                label(ui, "Entries", text::BODY_STRONG, c32(p.text_primary));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = space::SM;
                    if displays.len() > 1
                        && link(ui, "Identify displays", Some("display")).clicked()
                    {
                        identify = true;
                    }
                    label(
                        ui,
                        "Each app opens on its display, where it was.",
                        text::CAPTION,
                        c32(p.text_secondary),
                    );
                });
            });
            let entries = ed.result_entries(displays);
            list_frame(ui, &p, |ui| {
                ui.set_width(ui.available_width());
                if entries.is_empty() {
                    label(
                        ui,
                        "Pick at least one window above.",
                        text::CAPTION,
                        c32(p.text_secondary),
                    );
                }
                for (i, e) in entries.iter().enumerate() {
                    let (rr, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
                    icons::paint(
                        ui,
                        "window",
                        size::ICON_SM,
                        rr.left_center() + vec2(8.0, 0.0),
                        c32(p.text_secondary),
                    );
                    let cur = model::entry_display(e, displays);
                    let ng = ui.painter().layout_no_wrap(
                        e.exe_name().to_owned(),
                        font(&typography::BODY_STRONG),
                        c32(p.text_primary),
                    );
                    let nh = ng.size().y;
                    let (cap, cap_color) = match cur {
                        Some(_) => (model::placement_text(e).to_owned(), p.text_secondary),
                        None => (
                            format!("{}, not connected", model::short_device(&e.display.name)),
                            p.status_warning,
                        ),
                    };
                    let cg = ui.painter().layout_no_wrap(
                        cap,
                        font(&typography::CAPTION),
                        c32(cap_color),
                    );
                    let top = rr.center().y - (nh + cg.size().y) / 2.0;
                    ui.painter()
                        .galley(pos2(rr.left() + 28.0, top), ng, Color32::PLACEHOLDER);
                    let cap_x = if cur.is_none() {
                        let at = pos2(
                            rr.left() + 28.0 + size::ICON_SM / 2.0,
                            top + nh + cg.size().y / 2.0,
                        );
                        icons::paint(ui, "warning-filled", 12.0, at, c32(p.status_warning));
                        rr.left() + 28.0 + size::ICON_SM + space::XXS
                    } else {
                        rr.left() + 28.0
                    };
                    ui.painter()
                        .galley(pos2(cap_x, top + nh), cg, Color32::PLACEHOLDER);
                    let mut child = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(rr)
                            .layout(Layout::right_to_left(Align::Center)),
                    );
                    child.spacing_mut().item_spacing.x = space::SM;
                    if Button::icon("delete", format!("Remove {}", e.exe_name()))
                        .compact()
                        .show(&mut child)
                        .clicked()
                    {
                        remove = Some(i);
                    }
                    let mut pick = cur.unwrap_or(usize::MAX);
                    let numbers = model::display_numbers(displays);
                    let mut choices: Vec<(usize, String)> = displays
                        .iter()
                        .enumerate()
                        .map(|(d, info)| {
                            (
                                d,
                                format!(
                                    "Display {}{}",
                                    numbers[d],
                                    if info.primary { " (primary)" } else { "" }
                                ),
                            )
                        })
                        .collect();
                    if cur.is_none() {
                        choices.push((
                            usize::MAX,
                            format!("{} (not connected)", model::short_device(&e.display.name)),
                        ));
                    }
                    let r = parts::combo(
                        &mut child,
                        &format!("dw-entry-{i}"),
                        &mut pick,
                        &choices,
                        130.0,
                    );
                    child.ctx().accesskit_node_builder(r.id, |n| {
                        n.set_label(format!("Display for {}", e.exe_name()))
                    });
                    if r.changed() && pick != usize::MAX {
                        set = Some((i, pick));
                    }
                }
            });
        },
    );
    if let Some((i, d)) = set {
        ed.set_display(i, d, displays);
    }
    if let Some(i) = remove {
        ed.remove(i);
    }
    if refresh {
        s.emit(Effect::RefreshWindows);
    }
    if identify {
        s.emit(Effect::IdentifyDisplays);
    }
    match r {
        widgets::DialogResult::Open => {
            s.editor = Some(ed);
        }
        widgets::DialogResult::Secondary => {}
        widgets::DialogResult::Primary => match ed.save(&mut config.groups, displays) {
            Some(_) => {
                let created = ed.mode == model::EditorMode::New;
                s.toast(
                    Severity::Success,
                    if created {
                        "Group created"
                    } else {
                        "Group saved"
                    },
                    format!(
                        "{} starts {}.",
                        ed.name.trim(),
                        model::apps_text(ed.result_entries(displays).len())
                    ),
                );
                s.emit(Effect::ConfigChanged);
            }
            None => s.editor = Some(ed),
        },
    }
}

fn list_frame(ui: &mut Ui, p: &displaywise_platform::tokens::Palette, add: impl FnOnce(&mut Ui)) {
    egui::Frame::new()
        .fill(c32(p.surface_soft))
        .stroke(Stroke::new(size::STROKE, c32(p.stroke_card)))
        .corner_radius(corner(radius::MD))
        .inner_margin(Margin::symmetric(space::MD as i8, space::XS as i8))
        .show(ui, add);
}
