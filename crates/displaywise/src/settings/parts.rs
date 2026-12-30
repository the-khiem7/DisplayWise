//! Building blocks of the settings pages on top of the shared components:
//! the page title, section headers, cards whose rows run edge to edge, rows
//! whose text wraps instead of running under the control, links, keycaps and
//! the "Learn more" disclosure.

use crate::ui::style::{font, text};
use crate::ui::widgets::{self, Interact};
use crate::ui::{c32, icons};
use displaywise_platform::tokens::{radius, size, space, typography, Palette};
use eframe::egui::{
    self, pos2, vec2, Align, Color32, CornerRadius, Layout, Margin, Rect, Response, RichText, Role,
    Sense, Stroke, StrokeKind, TextStyle, Ui, WidgetInfo,
};
use std::collections::HashSet;

pub fn palette(ui: &Ui) -> Palette {
    widgets::theme(ui.ctx()).palette
}

/// A label in a type style and colour.
pub fn label(ui: &mut Ui, s: &str, style: &str, color: Color32) -> Response {
    ui.label(
        RichText::new(s)
            .text_style(TextStyle::Name(style.into()))
            .color(color),
    )
}

/// The page title (`type.title`) with an optional primary button on its
/// right; true when the button was pressed.
pub fn page_title(ui: &mut Ui, title: &str, action: Option<(&'static str, &str)>) -> bool {
    let p = palette(ui);
    let mut pressed = false;
    let (rect, head) = ui.allocate_exact_size(
        vec2(ui.available_width(), typography::TITLE.line),
        Sense::hover(),
    );
    head.widget_info(|| WidgetInfo::labeled(Role::Heading, true, title));
    let g = ui.painter().layout_no_wrap(
        title.to_owned(),
        font(&typography::TITLE),
        c32(p.text_primary),
    );
    ui.painter().galley(
        pos2(rect.left(), rect.center().y - g.size().y / 2.0),
        g,
        Color32::PLACEHOLDER,
    );
    if let Some((icon, a)) = action {
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect)
                .layout(Layout::right_to_left(Align::Center)),
        );
        pressed = widgets::Button::primary(a)
            .with_icon(icon)
            .show(&mut child)
            .clicked();
    }
    ui.add_space(space::XL - ui.spacing().item_spacing.y);
    pressed
}

/// A section header above a card.
pub fn section(ui: &mut Ui, title: &str) {
    let p = palette(ui);
    ui.add_space(space::LG);
    label(ui, title, text::BODY_STRONG, c32(p.text_primary));
    ui.add_space(space::XXS);
}

/// A card whose rows run to its edges: `space.lg` side padding, no padding
/// above and below, `radius.lg`, `elevation.1`.
pub fn card<R>(ui: &mut Ui, name: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let p = palette(ui);
    let t = widgets::theme(ui.ctx());
    let inner = egui::Frame::new()
        .fill(c32(p.surface_card))
        .stroke(Stroke::new(size::STROKE, c32(p.stroke_card)))
        .corner_radius(crate::ui::style::corner(radius::LG))
        .inner_margin(Margin::symmetric(space::LG as i8, 0))
        .shadow(crate::ui::style::shadow(
            &t,
            &displaywise_platform::tokens::elevation::LEVEL_1,
        ))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            add(ui)
        });
    inner
        .response
        .widget_info(|| WidgetInfo::labeled(Role::Group, true, name));
    inner.inner
}

/// A divider across the whole card, padding included.
pub fn divider(ui: &mut Ui) {
    let p = palette(ui);
    let (rect, _) =
        ui.allocate_exact_size(vec2(ui.available_width(), size::STROKE), Sense::hover());
    let full = Rect::from_min_max(
        pos2(rect.left() - space::LG + size::STROKE, rect.top()),
        pos2(rect.right() + space::LG - size::STROKE, rect.bottom()),
    );
    ui.painter()
        .rect_filled(full, CornerRadius::ZERO, c32(p.stroke_divider));
}

/// The line under a row title.
pub enum Desc<'a> {
    None,
    Text(&'a str),
    /// A small accent pill, for a state such as `Cursor locked to display 1`.
    Pill(&'static str, &'a str),
}

/// A settings row: an icon slot (kept empty without an icon, so titles line
/// up), the title and its line wrapped to the room left of the control, and
/// the control on the right. `reserve` is the width kept for the control.
/// The control gets the title as its accessible name and the line as its
/// description.
#[allow(clippy::too_many_arguments)]
pub fn row(
    ui: &mut Ui,
    icon: Option<&'static str>,
    title: &str,
    desc: Desc<'_>,
    reserve: f32,
    enabled: bool,
    control: impl FnOnce(&mut Ui) -> Response,
) -> Response {
    let p = palette(ui);
    let width = ui.available_width();
    let slot = size::ICON + space::MD;
    let text_w = (width - slot - reserve - space::MD).max(96.0);
    let (tc, dc) = if enabled {
        (p.text_primary, p.text_secondary)
    } else {
        (p.text_disabled, p.text_disabled)
    };
    let tg = ui.painter().layout(
        title.to_owned(),
        font(&typography::BODY_STRONG),
        c32(tc),
        text_w,
    );
    let dg = match &desc {
        Desc::Text(d) if !d.is_empty() => {
            Some(
                ui.painter()
                    .layout((*d).to_owned(), font(&typography::CAPTION), c32(dc), text_w),
            )
        }
        Desc::Pill(_, d) => Some(ui.painter().layout_no_wrap(
            (*d).to_owned(),
            font(&typography::CAPTION),
            c32(if enabled {
                p.accent_text
            } else {
                p.text_disabled
            }),
        )),
        _ => None,
    };
    let pill_extra = if matches!(desc, Desc::Pill(..)) {
        space::XS
    } else {
        0.0
    };
    let text_h = tg.size().y + dg.as_ref().map_or(0.0, |g| g.size().y + pill_extra);
    let base = if dg.is_some() {
        size::ROW_TALL
    } else {
        size::ROW
    };
    let height = base.max(text_h + 2.0 * space::MD);
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    if let Some(icon) = icon {
        icons::paint(
            ui,
            icon,
            size::ICON,
            pos2(rect.left() + size::ICON / 2.0, rect.center().y),
            c32(if enabled {
                p.text_secondary
            } else {
                p.text_disabled
            }),
        );
    }
    let x = rect.left() + slot;
    let top = rect.center().y - text_h / 2.0;
    let th = tg.size().y;
    ui.painter().galley(pos2(x, top), tg, Color32::PLACEHOLDER);
    let desc_text = match &desc {
        Desc::Text(d) => (*d).to_owned(),
        Desc::Pill(_, d) => (*d).to_owned(),
        Desc::None => String::new(),
    };
    if let Some(g) = dg {
        let y = top + th + pill_extra;
        if let Desc::Pill(icon, _) = desc {
            let pill = Rect::from_min_size(
                pos2(x, y - space::XXS),
                vec2(
                    size::ICON_SM + space::XS + g.size().x + 2.0 * space::SM,
                    g.size().y + space::XS,
                ),
            );
            ui.painter().rect_filled(
                pill,
                CornerRadius::same((pill.height() / 2.0) as u8),
                c32(p.accent_soft),
            );
            icons::paint(
                ui,
                icon,
                size::ICON_SM,
                pos2(
                    pill.left() + space::SM + size::ICON_SM / 2.0,
                    pill.center().y,
                ),
                c32(p.accent_text),
            );
            ui.painter().galley(
                pos2(
                    pill.left() + space::SM + size::ICON_SM + space::XS,
                    pill.center().y - g.size().y / 2.0,
                ),
                g,
                Color32::PLACEHOLDER,
            );
        } else {
            ui.painter().galley(pos2(x, y), g, Color32::PLACEHOLDER);
        }
    }
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::right_to_left(Align::Center)),
    );
    child.spacing_mut().item_spacing.x = space::SM;
    if !enabled {
        child.disable();
    }
    let resp = control(&mut child);
    let title = title.to_owned();
    ui.ctx().accesskit_node_builder(resp.id, |n| {
        if n.label().is_none() {
            n.set_label(title);
        }
        if !desc_text.is_empty() {
            n.set_description(desc_text);
        }
    });
    resp
}

/// A link: accent text with an optional trailing icon, subtle fill under
/// the pointer, role link.
pub fn link(ui: &mut Ui, label: &str, icon: Option<&'static str>) -> Response {
    let p = palette(ui);
    let g = ui.painter().layout_no_wrap(
        label.to_owned(),
        font(&typography::BODY),
        Color32::PLACEHOLDER,
    );
    let icon_w = if icon.is_some() {
        size::ICON_SM + space::XS
    } else {
        0.0
    };
    let w = g.size().x + icon_w + 2.0 * space::SM;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, size::CONTROL), Sense::click());
    let name = label.to_owned();
    resp.widget_info(|| WidgetInfo::labeled(Role::Link, true, &name));
    let fill = match Interact::of(&resp) {
        Interact::Rest => Color32::TRANSPARENT,
        Interact::Hover => c32(p.control_subtle_hover),
        Interact::Pressed => c32(p.control_subtle_pressed),
    };
    ui.painter()
        .rect_filled(rect, crate::ui::style::corner(radius::MD), fill);
    let c = c32(p.text_link);
    let x = rect.left() + space::SM;
    ui.painter()
        .galley(pos2(x, rect.center().y - g.size().y / 2.0), g.clone(), c);
    if let Some(icon) = icon {
        icons::paint(
            ui,
            icon,
            size::ICON_SM,
            pos2(
                x + g.size().x + space::XS + size::ICON_SM / 2.0,
                rect.center().y,
            ),
            c,
        );
    }
    if widgets::holds_focus(&resp) && widgets::keyboard_mode(ui.ctx()) {
        widgets::focus_ring(ui, rect, radius::MD);
    }
    resp
}

/// Keycaps of a hotkey in reading order, for a right-to-left row (the
/// caps are added last key first). `Not set` when empty.
pub fn keycaps_rtl(ui: &mut Ui, value: &str) {
    let p = palette(ui);
    if value.is_empty() {
        label(ui, "Not set", text::CAPTION, c32(p.text_secondary));
        return;
    }
    ui.spacing_mut().item_spacing.x = space::XS;
    for part in value.split('+').rev() {
        widgets::keycap(ui, part);
    }
}

/// A one-line help text with a `Learn more` disclosure that shows `more`.
pub fn learn_more(ui: &mut Ui, open: &mut HashSet<&'static str>, key: &'static str, more: &str) {
    let p = palette(ui);
    let is_open = open.contains(key);
    ui.add_space(space::XS);
    let resp = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = space::XS;
            let r = link(ui, "Learn more", None);
            let (ir, _) =
                ui.allocate_exact_size(vec2(size::ICON_SM, size::CONTROL), Sense::hover());
            icons::paint(
                ui,
                if is_open {
                    "chevron-down"
                } else {
                    "chevron-right"
                },
                size::ICON_SM,
                ir.center(),
                c32(p.text_link),
            );
            r
        })
        .inner;
    ui.ctx()
        .accesskit_node_builder(resp.id, |n| n.set_expanded(is_open));
    if resp.clicked() {
        if is_open {
            open.remove(key);
        } else {
            open.insert(key);
        }
    }
    if is_open {
        ui.add(
            egui::Label::new(
                RichText::new(more)
                    .text_style(TextStyle::Name(text::CAPTION.into()))
                    .color(c32(p.text_secondary)),
            )
            .wrap(),
        );
    }
}

/// An info bar whose action button sits under the message, for an action
/// with a long label. True when the button was pressed.
pub fn info_bar_action_below(
    ui: &mut Ui,
    severity: widgets::Severity,
    title: &str,
    message: &str,
    action: &str,
    action_icon: Option<&'static str>,
) -> bool {
    let p = palette(ui);
    let (status, soft) = severity.colors(&p);
    let mut pressed = false;
    let frame = egui::Frame::new()
        .fill(c32(soft))
        .stroke(Stroke::new(size::STROKE, c32(p.stroke_card)))
        .corner_radius(crate::ui::style::corner(radius::MD))
        .inner_margin(Margin::symmetric(space::LG as i8, space::MD as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = space::MD;
                let (r, _) = ui.allocate_exact_size(vec2(size::ICON, size::ICON), Sense::hover());
                icons::paint(ui, severity.icon(), size::ICON_SM, r.center(), c32(status));
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = space::SM;
                    let mut job = egui::text::LayoutJob::default();
                    job.append(
                        title,
                        0.0,
                        egui::TextFormat::simple(
                            font(&typography::BODY_STRONG),
                            c32(p.text_primary),
                        ),
                    );
                    job.append(
                        message,
                        space::SM,
                        egui::TextFormat::simple(font(&typography::BODY), c32(p.text_primary)),
                    );
                    job.wrap.max_width = ui.available_width();
                    ui.add(egui::Label::new(job).wrap());
                    let mut b = widgets::Button::secondary(action);
                    if let Some(i) = action_icon {
                        b = b.with_icon(i);
                    }
                    pressed = b.show(ui).clicked();
                });
            });
        });
    let name = format!("{title} {message}");
    ui.ctx().accesskit_node_builder(frame.response.id, |n| {
        n.set_role(severity.role());
        n.set_label(name);
        n.set_live(egui::accesskit::Live::Polite);
    });
    pressed
}

/// A check box with the accent fill and a check icon when on; `name` is its
/// accessible name. Space toggles it.
pub fn check_box(ui: &mut Ui, on: &mut bool, name: &str) -> Response {
    let p = palette(ui);
    let (rect, mut resp) = ui.allocate_exact_size(vec2(size::ICON, size::ICON), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let state = *on;
    resp.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, state, name));
    let st = Interact::of(&resp);
    let (fill, stroke) = if *on {
        (
            match st {
                Interact::Rest => p.accent_default,
                Interact::Hover => p.accent_hover,
                Interact::Pressed => p.accent_pressed,
            },
            None,
        )
    } else {
        (
            match st {
                Interact::Rest => p.control_fill,
                Interact::Hover => p.control_fill_hover,
                Interact::Pressed => p.control_fill_pressed,
            },
            Some(p.stroke_control_strong),
        )
    };
    boxed(
        ui,
        rect,
        radius::SM,
        c32(fill),
        stroke.map_or(Stroke::NONE, |c| Stroke::new(size::STROKE, c32(c))),
    );
    if *on {
        icons::paint(
            ui,
            "check",
            size::ICON_SM,
            rect.center(),
            c32(p.text_on_accent),
        );
    }
    if widgets::holds_focus(&resp) && widgets::keyboard_mode(ui.ctx()) {
        widgets::focus_ring(ui, rect, radius::SM);
    }
    resp
}

/// The width of the combo boxes of the General page, room for the longest
/// choice (`DisplayWise teal`) so both boxes are the same width.
pub const COMBO_WIDTH: f32 = 168.0;

/// A combo box of fixed width named for its row. The chosen item is drawn
/// in `color.text.primary` on the accent soft fill (egui's own colour for a
/// selected item is the accent text colour, too faint on that fill).
pub fn combo<T: PartialEq + Copy>(
    ui: &mut Ui,
    id: &str,
    value: &mut T,
    choices: &[(T, String)],
    width: f32,
) -> Response {
    let shown = choices
        .iter()
        .find(|(v, _)| v == value)
        .map(|(_, l)| l.clone())
        .unwrap_or_default();
    let mut changed = false;
    let chevron = c32(palette(ui).text_secondary);
    let text = c32(palette(ui).text_primary);
    let mut r = egui::ComboBox::from_id_salt(id)
        .width(width)
        .selected_text(shown)
        .icon(move |ui, rect, _, _| {
            icons::paint(ui, "chevron-down", size::ICON_SM, rect.center(), chevron);
        })
        .show_ui(ui, |ui| {
            for (v, l) in choices {
                let label = RichText::new(l).color(text);
                if ui.selectable_label(v == value, label).clicked() && v != value {
                    *value = *v;
                    changed = true;
                }
            }
        })
        .response;
    if changed {
        r.mark_changed();
    }
    r
}

/// Draws a dashed rectangle outline.
pub fn dashed_rect(ui: &Ui, rect: Rect, color: Color32) {
    let s = Stroke::new(size::STROKE, color);
    let pts = [
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
        rect.left_top(),
    ];
    ui.painter()
        .extend(egui::Shape::dashed_line(&pts, s, 4.0, 3.0));
}

/// A filled rounded box with a border.
pub fn boxed(ui: &Ui, rect: Rect, r: f32, fill: Color32, stroke: Stroke) {
    ui.painter().rect(
        rect,
        crate::ui::style::corner(r),
        fill,
        stroke,
        StrokeKind::Inside,
    );
}
