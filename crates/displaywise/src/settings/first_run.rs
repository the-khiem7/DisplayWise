//! The welcome content shown once, on the first start without a
//! configuration file: what the app does, its hotkeys, the start with Windows
//! switch, `Open settings` and `Done`.

use super::model::{Effect, Env};
use super::parts::{self, label};
use super::SettingsUi;
use crate::config::Config;
use crate::ui::style::{corner, shadow, text};
use crate::ui::widgets::{self, Button};
use crate::ui::{c32, icons, mark};
use displaywise_platform::tokens::{elevation, radius, size, space};
use eframe::egui::{self, vec2, Align, CornerRadius, Layout, Margin, Sense, Stroke, Ui};

/// The size of the welcome window in points (client area): its content with
/// one `space.xl` gap above the bottom row, so no empty band is left.
pub const SIZE: [f32; 2] = [640.0, 345.0];

pub fn show(s: &mut SettingsUi, ui: &mut Ui, config: &mut Config, env: &Env) {
    let p = parts::palette(ui);
    let t = widgets::theme(ui.ctx());
    let full = ui.max_rect();
    ui.painter()
        .rect_filled(full, CornerRadius::ZERO, c32(p.surface_layer));
    let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(full.shrink(space::XL)));
    let ui = &mut inner;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = space::LG;
        let (r, _) = ui.allocate_exact_size(vec2(size::ICON_XL, size::ICON_XL), Sense::hover());
        mark::paint(ui, r);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let h = label(
                ui,
                "Welcome to DisplayWise",
                text::SUBTITLE,
                c32(p.text_primary),
            );
            h.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Heading, true, "Welcome to DisplayWise")
            });
            ui.label(
                egui::RichText::new("It runs in the tray. Here is what it does.")
                    .color(c32(p.text_secondary)),
            );
        });
    });
    ui.add_space(space::XL);
    let gap = space::SM;
    let w = (ui.available_width() - 2.0 * gap) / 3.0;
    let features: [(&str, &str, &str, Option<&str>); 3] = [
        (
            "layout",
            "Window switcher",
            "Drag a window and drop it on a box to place it.",
            None,
        ),
        (
            "cursor-lock",
            "Cursor lock",
            "Keep the cursor on one display.",
            Some(config.hotkeys.lock_cursor.as_str()),
        ),
        (
            "display",
            "Quick panel",
            "Mic, screenshot, display mode and app groups.",
            Some(config.hotkeys.quick_panel.as_str()),
        ),
    ];
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for (icon, title, line, hotkey) in features {
            let r = egui::Frame::new()
                .fill(c32(p.surface_card))
                .stroke(Stroke::new(size::STROKE, c32(p.stroke_card)))
                .corner_radius(corner(radius::LG))
                .inner_margin(Margin::same(space::LG as i8))
                .shadow(shadow(&t, &elevation::LEVEL_1))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(w - 2.0 * space::LG);
                        ui.set_min_height(124.0);
                        ui.spacing_mut().item_spacing.y = space::XS;
                        let (ir, _) =
                            ui.allocate_exact_size(vec2(size::ICON, size::ICON), Sense::hover());
                        icons::paint(ui, icon, size::ICON, ir.center(), c32(p.accent_text));
                        ui.add_space(space::XS);
                        label(ui, title, text::BODY_STRONG, c32(p.text_primary));
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(line)
                                    .text_style(egui::TextStyle::Name(text::CAPTION.into()))
                                    .color(c32(p.text_secondary)),
                            )
                            .wrap(),
                        );
                        ui.add_space(space::SM);
                        match hotkey {
                            Some(h) if !h.is_empty() => {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = space::XS;
                                    for k in h.split('+') {
                                        widgets::keycap(ui, k);
                                    }
                                });
                            }
                            Some(_) => {
                                label(ui, "No hotkey set", text::CAPTION, c32(p.text_secondary));
                            }
                            None => {
                                label(ui, "Drag a window", text::CAPTION, c32(p.text_secondary));
                            }
                        }
                    })
                });
            r.response
                .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Group, true, title));
        }
    });
    // The bottom row: the switch on the left, the buttons on the right.
    let bottom = egui::Rect::from_min_max(
        egui::pos2(ui.max_rect().left(), ui.max_rect().bottom() - size::CONTROL),
        ui.max_rect().max,
    );
    let mut row = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(bottom)
            .layout(Layout::left_to_right(Align::Center)),
    );
    row.label(egui::RichText::new("Start with Windows").color(c32(p.text_primary)));
    let mut on = env.autostart.unwrap_or(false);
    let r = widgets::toggle(
        &mut row,
        &mut on,
        "Start with Windows",
        env.autostart.is_some(),
    );
    if r.changed() {
        s.emit(Effect::SetAutostart(on));
    }
    let mut done = None;
    row.with_layout(Layout::right_to_left(Align::Center), |ui| {
        if Button::primary("Done").show(ui).clicked() {
            done = Some(false);
        }
        if Button::secondary("Open settings").show(ui).clicked() {
            done = Some(true);
        }
    });
    if let Some(settings) = done {
        finish(s, config, settings);
    }
}

/// Closes the welcome for good: the flag is saved, and the pages show next.
pub fn finish(s: &mut SettingsUi, config: &mut Config, settings: bool) {
    s.first_run = false;
    config.first_run_seen = true;
    s.emit(Effect::ConfigChanged);
    s.emit(Effect::FirstRunDone { settings });
}
