//! The shared components of `docs/design/design-system.md` (Components):
//! each draws from the theme tokens, has its states, its keyboard behaviour
//! and an accessible role and name.
//!
//! The colours of each state are pure functions, tested on their own; the
//! widgets paint them and report their AccessKit node.

use super::style::{corner, font, shadow, text};
use super::{c32, icons};
use displaywise_platform::hotkey;
use displaywise_platform::raster::Color;
use displaywise_platform::theme::Theme;
use displaywise_platform::tokens::{
    elevation, motion, radius, size, space, typography, Palette, TypeStyle,
};
use eframe::egui::{
    self, accesskit, pos2, vec2, Align, Color32, CornerRadius, Event, EventFilter, Id, Key, Layout,
    Margin, Pos2, Rect, Response, Role, Sense, Shape, Stroke, StrokeKind, TextStyle, Ui, Vec2,
    WidgetInfo,
};
use std::time::Duration;

const TRANSPARENT: Color = Color::rgba(0, 0, 0, 0);

// ---------------------------------------------------------------------------
// Theme and input tracking

fn theme_id() -> Id {
    Id::unique("dw-theme")
}

/// Stores the theme the widgets draw with (set by [`super::style::apply`]).
pub fn set_theme(ctx: &egui::Context, theme: Theme) {
    ctx.data_mut(|d| d.insert_temp(theme_id(), theme));
}

/// The theme the widgets draw with; the light theme until one is set.
pub fn theme(ctx: &egui::Context) -> Theme {
    ctx.data(|d| d.get_temp(theme_id())).unwrap_or(Theme::LIGHT)
}

fn palette(ui: &Ui) -> Palette {
    theme(ui.ctx()).palette
}

/// True after keyboard navigation and until the next pointer press; the focus
/// ring is shown only then, never on a mouse press.
pub fn keyboard_mode(ctx: &egui::Context) -> bool {
    let id = Id::unique("dw-keyboard-mode");
    let (keys, pointer) = ctx.input(|i| {
        let keys = i.events.iter().any(|e| {
            matches!(
                e,
                Event::Key {
                    key: Key::Tab
                        | Key::ArrowLeft
                        | Key::ArrowRight
                        | Key::ArrowUp
                        | Key::ArrowDown
                        | Key::Home
                        | Key::End,
                    pressed: true,
                    ..
                }
            )
        });
        (keys, i.pointer.any_pressed())
    });
    ctx.data_mut(|d| {
        let mode = d.get_temp_mut_or_insert_with(id, || false);
        if pointer {
            *mode = false;
        } else if keys {
            *mode = true;
        }
        *mode
    })
}

/// Pointer state of a widget.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Interact {
    Rest,
    Hover,
    Pressed,
}

impl Interact {
    pub fn of(resp: &Response) -> Interact {
        if resp.is_pointer_button_down_on() {
            Interact::Pressed
        } else if resp.hovered() {
            Interact::Hover
        } else {
            Interact::Rest
        }
    }
}

/// Paints the two-ring keyboard focus outline around `rect` of a control with
/// corner radius `r` (the ring radius is `r` plus 2 points).
pub fn focus_ring(ui: &Ui, rect: Rect, r: f32) {
    let p = palette(ui);
    let inner = rect.expand(size::FOCUS_RING_INNER / 2.0);
    let outer = rect.expand(size::FOCUS_RING_INNER + size::FOCUS_RING / 2.0);
    ui.painter().rect_stroke(
        inner,
        corner(r + 1.0),
        Stroke::new(size::FOCUS_RING_INNER, c32(p.focus_inner)),
        StrokeKind::Middle,
    );
    ui.painter().rect_stroke(
        outer,
        corner(r + 2.0),
        Stroke::new(size::FOCUS_RING, c32(p.focus_outer)),
        StrokeKind::Middle,
    );
}

/// True when the widget holds egui's keyboard focus. Unlike
/// [`Response::has_focus`] this does not also ask whether the native window
/// is the active one: a window can take clicks and keys while Windows still
/// reports another window active (input sent to a background window, or the
/// focus notice arriving after the click), and the focus state must not be
/// dropped then.
pub fn holds_focus(resp: &Response) -> bool {
    resp.ctx.memory(|m| m.has_focus(resp.id))
}

fn ring_if_focused(ui: &Ui, resp: &Response, rect: Rect, r: f32) {
    if holds_focus(resp) && keyboard_mode(ui.ctx()) {
        focus_ring(ui, rect, r);
    }
}

fn describe(ui: &Ui, id: Id, description: &str) {
    if description.is_empty() {
        return;
    }
    ui.ctx()
        .accesskit_node_builder(id, |n| n.set_description(description.to_owned()));
}

fn galley(ui: &Ui, text: &str, style: &TypeStyle, color: Color32) -> std::sync::Arc<egui::Galley> {
    ui.painter()
        .layout_no_wrap(text.to_owned(), font(style), color)
}

/// A one-line galley cut with an ellipsis at `max_width`.
fn galley_elided(
    ui: &Ui,
    text: &str,
    style: &TypeStyle,
    color: Color32,
    max_width: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font(style), color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_width.max(1.0));
    ui.painter().layout_job(job)
}

fn paint_galley_left(ui: &Ui, g: std::sync::Arc<egui::Galley>, left: f32, center_y: f32) {
    let pos = pos2(left, center_y - g.size().y / 2.0);
    ui.painter().galley(pos, g, Color32::PLACEHOLDER);
}

// ---------------------------------------------------------------------------
// Buttons

/// The three button kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    Primary,
    Secondary,
    Subtle,
}

/// Fill, border and label colour of a button state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Paint {
    pub fill: Color,
    pub stroke: Option<Color>,
    pub text: Color,
}

/// The colours of a button kind in a state.
pub fn button_paint(p: &Palette, kind: ButtonKind, state: Interact, enabled: bool) -> Paint {
    match (kind, enabled) {
        (ButtonKind::Primary, false) => Paint {
            fill: p.accent_disabled,
            stroke: None,
            text: p.text_disabled,
        },
        (ButtonKind::Primary, true) => Paint {
            fill: match state {
                Interact::Rest => p.accent_default,
                Interact::Hover => p.accent_hover,
                Interact::Pressed => p.accent_pressed,
            },
            stroke: None,
            text: p.text_on_accent,
        },
        (ButtonKind::Secondary, false) => Paint {
            fill: p.control_fill_disabled,
            stroke: Some(p.stroke_control),
            text: p.text_disabled,
        },
        (ButtonKind::Secondary, true) => Paint {
            fill: match state {
                Interact::Rest => p.control_fill,
                Interact::Hover => p.control_fill_hover,
                Interact::Pressed => p.control_fill_pressed,
            },
            stroke: Some(p.stroke_control),
            text: if state == Interact::Pressed {
                p.text_secondary
            } else {
                p.control_text
            },
        },
        (ButtonKind::Subtle, false) => Paint {
            fill: TRANSPARENT,
            stroke: None,
            text: p.text_disabled,
        },
        (ButtonKind::Subtle, true) => Paint {
            fill: match state {
                Interact::Rest => TRANSPARENT,
                Interact::Hover => p.control_subtle_hover,
                Interact::Pressed => p.control_subtle_pressed,
            },
            stroke: None,
            text: p.control_text,
        },
    }
}

/// A primary, secondary or subtle button; build it, then [`Button::show`].
#[derive(Debug, Clone)]
pub struct Button {
    kind: ButtonKind,
    label: String,
    icon: Option<&'static str>,
    icon_only: bool,
    enabled: bool,
    busy: bool,
    compact: bool,
    tooltip: Option<String>,
}

impl Button {
    fn new(kind: ButtonKind, label: impl Into<String>) -> Self {
        Self {
            kind,
            label: label.into(),
            icon: None,
            icon_only: false,
            enabled: true,
            busy: false,
            compact: false,
            tooltip: None,
        }
    }
    pub fn primary(label: impl Into<String>) -> Self {
        Self::new(ButtonKind::Primary, label)
    }
    pub fn secondary(label: impl Into<String>) -> Self {
        Self::new(ButtonKind::Secondary, label)
    }
    pub fn subtle(label: impl Into<String>) -> Self {
        Self::new(ButtonKind::Subtle, label)
    }
    /// A square subtle button with only an icon; `name` is its accessible
    /// name and its tooltip.
    pub fn icon(icon: &'static str, name: impl Into<String>) -> Self {
        let name = name.into();
        let mut b = Self::new(ButtonKind::Subtle, name.clone());
        b.icon = Some(icon);
        b.icon_only = true;
        b.tooltip = Some(name);
        b
    }
    pub fn with_icon(mut self, icon: &'static str) -> Self {
        self.icon = Some(icon);
        self
    }
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
    /// Busy: the label stays, a progress ring replaces the icon and the button
    /// is disabled.
    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }
    /// `size.control-compact` high, for list rows.
    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }
    pub fn tooltip(mut self, text: impl Into<String>) -> Self {
        self.tooltip = Some(text.into());
        self
    }

    pub fn show(self, ui: &mut Ui) -> Response {
        let p = palette(ui);
        let enabled = self.enabled && !self.busy;
        let height = if self.compact {
            size::CONTROL_COMPACT
        } else {
            size::CONTROL
        };
        let icon_pt = if self.compact {
            size::ICON_SM
        } else {
            size::ICON
        };
        let label = (!self.icon_only)
            .then(|| galley(ui, &self.label, &typography::BODY, Color32::PLACEHOLDER));
        let has_icon = self.icon.is_some() || self.busy;
        let width = if self.icon_only {
            height
        } else {
            let text_w = label.as_ref().map_or(0.0, |g| g.size().x);
            let icon_w = if has_icon { icon_pt + space::SM } else { 0.0 };
            let w = text_w + icon_w + 2.0 * space::MD;
            if self.kind == ButtonKind::Subtle {
                w
            } else {
                w.max(size::BUTTON_MIN_WIDTH)
            }
        };
        let sense = if enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, mut resp) = ui.allocate_exact_size(vec2(width, height), sense);
        let label_text = self.label.clone();
        resp.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, &label_text));
        if ui.is_rect_visible(rect) {
            let paint = button_paint(&p, self.kind, Interact::of(&resp), enabled);
            let r = corner(radius::MD);
            ui.painter().rect(
                rect,
                r,
                c32(paint.fill),
                paint
                    .stroke
                    .map_or(Stroke::NONE, |c| Stroke::new(size::STROKE, c32(c))),
                StrokeKind::Inside,
            );
            let fg = c32(paint.text);
            let content_w = if self.icon_only {
                icon_pt
            } else {
                label.as_ref().map_or(0.0, |g| g.size().x)
                    + if has_icon { icon_pt + space::SM } else { 0.0 }
            };
            let mut x = rect.center().x - content_w / 2.0;
            if self.busy {
                paint_ring(
                    ui,
                    pos2(x + icon_pt / 2.0, rect.center().y),
                    size::PROGRESS_SM,
                    None,
                    fg,
                );
                x += icon_pt + space::SM;
            } else if let Some(icon) = self.icon {
                icons::paint(
                    ui,
                    icon,
                    icon_pt,
                    pos2(x + icon_pt / 2.0, rect.center().y),
                    fg,
                );
                x += icon_pt + space::SM;
            }
            if let Some(g) = label {
                let pos = pos2(x, rect.center().y - g.size().y / 2.0);
                ui.painter().galley(pos, g, fg);
            }
            ring_if_focused(ui, &resp, rect, radius::MD);
        }
        if let Some(tip) = &self.tooltip {
            resp = tooltip(resp, tip);
        }
        resp
    }
}

// ---------------------------------------------------------------------------
// Tooltip

/// Adds a tooltip: after 500 ms of hover (the style delay), or at once while
/// the control has keyboard focus. The text is also the control's description.
pub fn tooltip(resp: Response, text: &str) -> Response {
    describe_ctx(&resp.ctx, resp.id, text);
    if holds_focus(&resp) && keyboard_mode(&resp.ctx) {
        resp.show_tooltip_text(text.to_owned());
        resp
    } else {
        resp.on_hover_text(text.to_owned())
    }
}

fn describe_ctx(ctx: &egui::Context, id: Id, description: &str) {
    if !description.is_empty() {
        ctx.accesskit_node_builder(id, |n| n.set_description(description.to_owned()));
    }
}

// ---------------------------------------------------------------------------
// Progress ring

fn paint_ring(ui: &Ui, center: Pos2, diameter: f32, fraction: Option<f32>, color: Color32) {
    let r = diameter / 2.0 - 1.0;
    let (start, sweep) = match fraction {
        Some(f) => (
            -std::f32::consts::FRAC_PI_2,
            f.clamp(0.0, 1.0) * std::f32::consts::TAU,
        ),
        None => {
            let reduced = theme(ui.ctx()).reduced_motion;
            let t = if reduced {
                0.0
            } else {
                ui.ctx().request_repaint_after(Duration::from_millis(16));
                ui.input(|i| i.time) as f32
            };
            (t * std::f32::consts::TAU, std::f32::consts::TAU * 0.7)
        }
    };
    let steps = 32;
    let points: Vec<Pos2> = (0..=steps)
        .map(|i| {
            let a = start + sweep * i as f32 / steps as f32;
            pos2(center.x + r * a.cos(), center.y + r * a.sin())
        })
        .collect();
    ui.painter()
        .add(Shape::line(points, Stroke::new(2.0, color)));
}

/// A progress ring of `size.progress-sm` or `size.progress-lg`; `fraction`
/// `None` is indeterminate (a still arc with reduced motion).
pub fn progress_ring(ui: &mut Ui, diameter: f32, fraction: Option<f32>, name: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(diameter), Sense::hover());
    resp.widget_info(|| {
        let mut info = WidgetInfo::labeled(Role::ProgressIndicator, true, name);
        info.value = fraction.map(|f| f as f64);
        info
    });
    let p = palette(ui);
    paint_ring(ui, rect.center(), diameter, fraction, c32(p.accent_default));
    resp
}

// ---------------------------------------------------------------------------
// Toggle switch

/// Track, border and thumb colour of a toggle, and the thumb diameter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TogglePaint {
    pub track: Color,
    pub border: Option<Color>,
    pub thumb: Color,
    pub thumb_size: f32,
}

/// The colours of a toggle in a state. Pressed widens the thumb by 3 points.
pub fn toggle_paint(p: &Palette, on: bool, state: Interact, enabled: bool) -> TogglePaint {
    let base = if on {
        size::TOGGLE_THUMB_ON
    } else {
        size::TOGGLE_THUMB_OFF
    };
    let thumb_size = if enabled && state == Interact::Pressed {
        base + 3.0
    } else {
        base
    };
    match (on, enabled) {
        (true, true) => TogglePaint {
            track: if state == Interact::Rest {
                p.accent_default
            } else {
                p.accent_hover
            },
            border: None,
            thumb: p.text_on_accent,
            thumb_size,
        },
        (false, true) => TogglePaint {
            track: if state == Interact::Rest {
                TRANSPARENT
            } else {
                p.control_subtle_hover
            },
            border: Some(p.control_toggle_off),
            thumb: p.control_toggle_off,
            thumb_size,
        },
        (true, false) => TogglePaint {
            track: p.accent_disabled,
            border: None,
            thumb: p.text_disabled,
            thumb_size,
        },
        (false, false) => TogglePaint {
            track: TRANSPARENT,
            border: Some(p.text_disabled),
            thumb: p.text_disabled,
            thumb_size,
        },
    }
}

/// A toggle switch with its `On` / `Off` text on the left. `name` is the
/// accessible name (the row title). Space or Enter toggles it.
pub fn toggle(ui: &mut Ui, on: &mut bool, name: &str, enabled: bool) -> Response {
    let p = palette(ui);
    let word_w = galley(ui, "Off", &typography::BODY, Color32::PLACEHOLDER)
        .size()
        .x
        .max(
            galley(ui, "On", &typography::BODY, Color32::PLACEHOLDER)
                .size()
                .x,
        );
    let desired = vec2(word_w + space::MD + size::TOGGLE_WIDTH, size::CONTROL);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, mut resp) = ui.allocate_exact_size(desired, sense);
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let state = *on;
    resp.widget_info(|| WidgetInfo::selected(Role::Switch, enabled, state, name));
    if ui.is_rect_visible(rect) {
        let paint = toggle_paint(&p, *on, Interact::of(&resp), enabled);
        let t = theme(ui.ctx());
        let how_on = ui
            .ctx()
            .animate_bool_with_time(resp.id, *on, t.duration(motion::NORMAL_MS));
        let track = Rect::from_min_size(
            pos2(
                rect.right() - size::TOGGLE_WIDTH,
                rect.center().y - size::TOGGLE_HEIGHT / 2.0,
            ),
            vec2(size::TOGGLE_WIDTH, size::TOGGLE_HEIGHT),
        );
        let pill = CornerRadius::same((size::TOGGLE_HEIGHT / 2.0) as u8);
        ui.painter().rect(
            track,
            pill,
            c32(paint.track),
            paint
                .border
                .map_or(Stroke::NONE, |c| Stroke::new(size::STROKE, c32(c))),
            StrokeKind::Inside,
        );
        let inset = size::TOGGLE_HEIGHT / 2.0;
        let x = egui::lerp((track.left() + inset)..=(track.right() - inset), how_on);
        ui.painter().circle_filled(
            pos2(x, track.center().y),
            paint.thumb_size / 2.0,
            c32(paint.thumb),
        );
        let word = if *on { "On" } else { "Off" };
        let color = if enabled {
            p.text_primary
        } else {
            p.text_disabled
        };
        let g = galley(ui, word, &typography::BODY, c32(color));
        paint_galley_left(ui, g, rect.left(), rect.center().y);
        ring_if_focused(ui, &resp, track, size::TOGGLE_HEIGHT / 2.0);
    }
    resp
}

// ---------------------------------------------------------------------------
// Segmented control

/// One segment: an optional icon and a short label.
#[derive(Debug, Clone, Copy)]
pub struct Segment {
    pub icon: Option<&'static str>,
    pub label: &'static str,
}

/// The selection after an arrow key: Left and Up move back, Right and Down
/// move on, Home and End jump; the ends do not wrap. `None` stays `None`
/// until a key picks the first segment.
pub fn segment_after_key(selected: Option<usize>, count: usize, key: Key) -> Option<usize> {
    if count == 0 {
        return None;
    }
    let last = count - 1;
    match (key, selected) {
        (Key::Home, _) => Some(0),
        (Key::End, _) => Some(last),
        (Key::ArrowLeft | Key::ArrowUp, Some(i)) => Some(i.saturating_sub(1)),
        (Key::ArrowRight | Key::ArrowDown, Some(i)) => Some((i + 1).min(last)),
        (Key::ArrowLeft | Key::ArrowUp | Key::ArrowRight | Key::ArrowDown, None) => Some(0),
        _ => selected,
    }
}

/// A segmented control (radio group) named `name`; `large` uses
/// `size.control-panel` height. Returns the group response, changed when the
/// selection changed by a click or an arrow key.
pub fn segmented(
    ui: &mut Ui,
    name: &str,
    selected: &mut Option<usize>,
    segments: &[Segment],
    width: f32,
    large: bool,
    enabled: bool,
) -> Response {
    let p = palette(ui);
    let t = theme(ui.ctx());
    let height = if large {
        size::CONTROL_PANEL
    } else {
        size::CONTROL
    };
    let (rect, mut group) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    group.widget_info(|| WidgetInfo::labeled(Role::RadioGroup, enabled, name));
    let n = segments.len().max(1);
    let seg_w = rect.width() / n as f32;
    let r = corner(radius::MD);
    ui.painter().rect(
        rect,
        r,
        c32(if enabled {
            p.control_fill
        } else {
            p.control_fill_disabled
        }),
        Stroke::new(size::STROKE, c32(p.stroke_control)),
        StrokeKind::Inside,
    );
    // Sliding indicator.
    if let Some(sel) = *selected {
        let x = ui.ctx().animate_value_with_time(
            group.id.with("indicator"),
            sel as f32,
            t.duration(motion::NORMAL_MS),
        );
        let ind = Rect::from_min_size(
            pos2(rect.left() + x * seg_w, rect.top()),
            vec2(seg_w, height),
        )
        .shrink(2.0);
        let fill = if enabled {
            p.accent_default
        } else {
            p.accent_disabled
        };
        ui.painter()
            .rect_filled(ind, corner(radius::MD - 2.0), c32(fill));
    }
    let mut changed_to = None;
    let mut focused = None;
    for (i, seg) in segments.iter().enumerate() {
        let srect = Rect::from_min_size(
            pos2(rect.left() + i as f32 * seg_w, rect.top()),
            vec2(seg_w, height),
        );
        let id = group.id.with(i);
        let sense = if enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let resp = ui.interact(srect, id, sense);
        let is_sel = *selected == Some(i);
        resp.widget_info(|| WidgetInfo::selected(Role::RadioButton, enabled, is_sel, seg.label));
        ui.ctx()
            .accesskit_node_builder(id, |n| n.set_selected(is_sel));
        if resp.clicked() && !is_sel {
            changed_to = Some(i);
        }
        if holds_focus(&resp) {
            focused = Some(i);
        }
        let state = Interact::of(&resp);
        if !is_sel && enabled && state != Interact::Rest {
            let fill = if state == Interact::Pressed {
                p.control_subtle_pressed
            } else {
                p.control_subtle_hover
            };
            ui.painter()
                .rect_filled(srect.shrink(2.0), corner(radius::MD - 2.0), c32(fill));
        }
        let fg = if !enabled {
            p.text_disabled
        } else if is_sel {
            p.text_on_accent
        } else {
            p.text_primary
        };
        if large && seg.icon.is_some() {
            // Icon over a caption label, as on the quick panel.
            let g = galley_elided(
                ui,
                seg.label,
                &typography::CAPTION,
                c32(fg),
                seg_w - space::XS,
            );
            let total = size::ICON_SM + g.size().y;
            let top = srect.center().y - total / 2.0;
            if let Some(icon) = seg.icon {
                icons::paint(
                    ui,
                    icon,
                    size::ICON_SM,
                    pos2(srect.center().x, top + size::ICON_SM / 2.0),
                    c32(fg),
                );
            }
            let gx = srect.center().x - g.size().x / 2.0;
            ui.painter()
                .galley(pos2(gx, top + size::ICON_SM), g, Color32::PLACEHOLDER);
        } else {
            let icon_w = if seg.icon.is_some() {
                size::ICON_SM + space::XS
            } else {
                0.0
            };
            let g = galley_elided(
                ui,
                seg.label,
                &typography::BODY,
                c32(fg),
                seg_w - icon_w - space::SM,
            );
            let mut x = srect.center().x - (g.size().x + icon_w) / 2.0;
            if let Some(icon) = seg.icon {
                icons::paint(
                    ui,
                    icon,
                    size::ICON_SM,
                    pos2(x + size::ICON_SM / 2.0, srect.center().y),
                    c32(fg),
                );
                x += icon_w;
            }
            paint_galley_left(ui, g, x, srect.center().y);
        }
        ring_if_focused(ui, &resp, srect, radius::MD);
    }
    // Arrow keys move the selection while a segment has focus.
    if let Some(i) = focused {
        let keys: Vec<Key> = ui.input(|inp| {
            [
                Key::ArrowLeft,
                Key::ArrowRight,
                Key::ArrowUp,
                Key::ArrowDown,
                Key::Home,
                Key::End,
            ]
            .into_iter()
            .filter(|k| inp.key_pressed(*k))
            .collect()
        });
        let mut sel = selected.or(Some(i));
        for k in &keys {
            sel = segment_after_key(sel, segments.len(), *k);
        }
        if !keys.is_empty() && sel != *selected {
            changed_to = sel;
        }
        if let Some(s) = changed_to {
            ui.memory_mut(|m| m.request_focus(group.id.with(s)));
        }
    }
    if let Some(s) = changed_to {
        if *selected != Some(s) {
            *selected = Some(s);
            group.mark_changed();
        }
    }
    group
}

// ---------------------------------------------------------------------------
// Navigation

/// Fill and pill of a nav item.
pub fn nav_fill(p: &Palette, selected: bool, state: Interact) -> (Color, Option<Color>) {
    let fill = match state {
        Interact::Pressed => p.control_subtle_pressed,
        Interact::Hover => p.control_subtle_hover,
        Interact::Rest if selected => p.control_subtle_hover,
        Interact::Rest => TRANSPARENT,
    };
    (fill, selected.then_some(p.accent_default))
}

/// One nav item (role tab). Use [`nav`] for the list with arrow keys.
pub fn nav_item(
    ui: &mut Ui,
    icon: &'static str,
    label: &str,
    selected: bool,
    width: f32,
) -> Response {
    let p = palette(ui);
    let (rect, resp) = ui.allocate_exact_size(vec2(width, size::NAV_ITEM), Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(Role::Tab, true, label));
    ui.ctx()
        .accesskit_node_builder(resp.id, |n| n.set_selected(selected));
    if ui.is_rect_visible(rect) {
        let (fill, pill) = nav_fill(&p, selected, Interact::of(&resp));
        ui.painter()
            .rect_filled(rect, corner(radius::MD), c32(fill));
        if let Some(c) = pill {
            let pr = Rect::from_center_size(
                pos2(
                    rect.left() + size::NAV_PILL_WIDTH / 2.0 + 1.0,
                    rect.center().y,
                ),
                vec2(size::NAV_PILL_WIDTH, size::NAV_PILL_HEIGHT),
            );
            ui.painter().rect_filled(pr, CornerRadius::same(2), c32(c));
        }
        let fg = c32(p.text_primary);
        let ix = rect.left() + space::MD + size::ICON / 2.0;
        icons::paint(ui, icon, size::ICON, pos2(ix, rect.center().y), fg);
        if width > size::NAV_WIDTH_COMPACT {
            let g = galley(ui, label, &typography::BODY, fg);
            paint_galley_left(ui, g, ix + size::ICON / 2.0 + space::MD, rect.center().y);
        }
        ring_if_focused(ui, &resp, rect, radius::MD);
    }
    if width <= size::NAV_WIDTH_COMPACT {
        return tooltip(resp, label);
    }
    resp
}

/// The navigation list (role tab list): one item per entry; Up and Down move
/// the selection while an item has focus. True when the selection changed.
pub fn nav(ui: &mut Ui, items: &[(&'static str, &str)], selected: &mut usize, width: f32) -> bool {
    let list_id = ui.scope_id().with("dw-nav");
    let list = ui.interact(Rect::NOTHING, list_id, Sense::hover());
    list.widget_info(|| WidgetInfo::labeled(Role::TabList, true, "Settings pages"));
    let mut changed = false;
    let mut focus = None;
    let mut ids = Vec::new();
    ui.spacing_mut().item_spacing.y = space::XS;
    for (i, (icon, label)) in items.iter().enumerate() {
        let resp = nav_item(ui, icon, label, *selected == i, width);
        ids.push(resp.id);
        if resp.clicked() && *selected != i {
            *selected = i;
            changed = true;
        }
        if holds_focus(&resp) {
            focus = Some(i);
        }
    }
    if let Some(i) = focus {
        let key = ui.input(|inp| {
            [Key::ArrowUp, Key::ArrowDown, Key::Home, Key::End]
                .into_iter()
                .find(|k| inp.key_pressed(*k))
        });
        if let Some(k) = key {
            if let Some(next) = segment_after_key(Some(i), items.len(), k) {
                if next != *selected {
                    *selected = next;
                    changed = true;
                }
                ui.memory_mut(|m| m.request_focus(ids[next]));
            }
        }
    }
    changed
}

// ---------------------------------------------------------------------------
// Card and settings row

/// A card (`elevation.1`, `radius.lg`, `space.lg` padding) named `name` for
/// screen readers.
pub fn card<R>(ui: &mut Ui, name: &str, add: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<R> {
    let p = palette(ui);
    let t = theme(ui.ctx());
    let inner = egui::Frame::new()
        .fill(c32(p.surface_card))
        .stroke(Stroke::new(size::STROKE, c32(p.stroke_card)))
        .corner_radius(corner(radius::LG))
        .inner_margin(Margin::same(space::LG as i8))
        .shadow(shadow(&t, &elevation::LEVEL_1))
        .show(ui, add);
    inner
        .response
        .widget_info(|| WidgetInfo::labeled(Role::Group, true, name));
    inner
}

/// A settings row: optional icon, title and one description line on the
/// left, the control on the right. The control gets the title as its
/// accessible name and the description as its description.
pub fn settings_row(
    ui: &mut Ui,
    icon: Option<&'static str>,
    title: &str,
    description: &str,
    enabled: bool,
    control: impl FnOnce(&mut Ui) -> Response,
) -> Response {
    let p = palette(ui);
    let height = if description.is_empty() {
        size::ROW
    } else {
        size::ROW_TALL
    };
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let mut x = rect.left();
    if let Some(icon) = icon {
        icons::paint(
            ui,
            icon,
            size::ICON,
            pos2(x + size::ICON / 2.0, rect.center().y),
            c32(p.text_secondary),
        );
        x += size::ICON + space::MD;
    }
    let title_c = if enabled {
        p.text_primary
    } else {
        p.text_disabled
    };
    let tg = galley(ui, title, &typography::BODY_STRONG, c32(title_c));
    if description.is_empty() {
        paint_galley_left(ui, tg, x, rect.center().y);
    } else {
        let dg = galley(
            ui,
            description,
            &typography::CAPTION,
            c32(if enabled {
                p.text_secondary
            } else {
                p.text_disabled
            }),
        );
        let total = tg.size().y + dg.size().y;
        let top = rect.center().y - total / 2.0;
        let th = tg.size().y;
        ui.painter().galley(pos2(x, top), tg, Color32::PLACEHOLDER);
        ui.painter()
            .galley(pos2(x, top + th), dg, Color32::PLACEHOLDER);
    }
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::right_to_left(Align::Center)),
    );
    if !enabled {
        child.disable();
    }
    let resp = control(&mut child);
    ui.ctx().accesskit_node_builder(resp.id, |n| {
        n.set_label(title.to_owned());
        if !description.is_empty() {
            n.set_description(description.to_owned());
        }
    });
    resp
}

/// A divider between rows of one card.
pub fn divider(ui: &mut Ui) {
    let p = palette(ui);
    let (rect, _) =
        ui.allocate_exact_size(vec2(ui.available_width(), size::STROKE), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::ZERO, c32(p.stroke_divider));
}

// ---------------------------------------------------------------------------
// Tile

/// What a tile does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TileKind {
    /// An on/off tile (role toggle button) with its state.
    Toggle(bool),
    /// An action (role button).
    Action,
}

/// Whether a tile can be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TileState {
    Ready,
    Disabled,
    /// The label stays, a progress ring replaces the icon; disabled.
    Busy,
    /// Disabled look with the reason as caption, for example `No microphone`.
    Unavailable(String),
}

/// A quick panel tile.
#[derive(Debug, Clone)]
pub struct Tile {
    pub icon: &'static str,
    /// Filled icon shown when on, when the icon has one.
    pub icon_on: Option<&'static str>,
    pub label: String,
    /// State caption in words (`On`, `Muted`, ...).
    pub caption: String,
    pub kind: TileKind,
    pub state: TileState,
}

/// Fill, border, icon and text colours of a tile.
pub fn tile_paint(
    p: &Palette,
    on: bool,
    state: Interact,
    usable: bool,
) -> (Color, Option<Color>, Color, Color) {
    if !usable {
        return (
            p.control_fill_disabled,
            Some(p.stroke_control),
            p.text_disabled,
            p.text_disabled,
        );
    }
    if on {
        let fill = match state {
            Interact::Rest => p.accent_default,
            Interact::Hover => p.accent_hover,
            Interact::Pressed => p.accent_pressed,
        };
        (fill, None, p.text_on_accent, p.text_on_accent)
    } else {
        let fill = match state {
            Interact::Rest => p.control_fill,
            Interact::Hover => p.control_fill_hover,
            Interact::Pressed => p.control_fill_pressed,
        };
        (
            fill,
            Some(p.stroke_control),
            p.text_primary,
            p.text_secondary,
        )
    }
}

impl Tile {
    pub fn show(&self, ui: &mut Ui, width: f32) -> Response {
        let p = palette(ui);
        let usable = self.state == TileState::Ready;
        let on = matches!(self.kind, TileKind::Toggle(true));
        let sense = if usable {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, resp) = ui.allocate_exact_size(vec2(width, size::TILE), sense);
        let caption = match &self.state {
            TileState::Unavailable(reason) => reason.clone(),
            _ => self.caption.clone(),
        };
        let label = self.label.clone();
        let kind = self.kind;
        resp.widget_info(|| match kind {
            TileKind::Toggle(state) => WidgetInfo::selected(Role::Button, usable, state, &label),
            TileKind::Action => WidgetInfo::labeled(Role::Button, usable, &label),
        });
        describe(ui, resp.id, &caption);
        if ui.is_rect_visible(rect) {
            let (fill, stroke, icon_c, cap_c) = tile_paint(&p, on, Interact::of(&resp), usable);
            ui.painter().rect(
                rect,
                corner(radius::LG),
                c32(fill),
                stroke.map_or(Stroke::NONE, |c| Stroke::new(size::STROKE, c32(c))),
                StrokeKind::Inside,
            );
            let inner = rect.shrink2(vec2(space::MD, space::SM));
            let icon_center = pos2(
                inner.left() + size::ICON_LG / 2.0,
                inner.top() + size::ICON_LG / 2.0,
            );
            if self.state == TileState::Busy {
                paint_ring(ui, icon_center, size::PROGRESS_SM, None, c32(icon_c));
            } else {
                let icon = if on {
                    self.icon_on.unwrap_or(self.icon)
                } else {
                    self.icon
                };
                icons::paint(ui, icon, size::ICON_LG, icon_center, c32(icon_c));
            }
            // Icon top left, state caption top right, label bottom left.
            let text_c = if usable { icon_c } else { p.text_disabled };
            let lg = galley(ui, &self.label, &typography::BODY_STRONG, c32(text_c));
            let cap_room = inner.width() - size::ICON_LG - space::SM;
            let cg = galley_elided(ui, &caption, &typography::CAPTION, c32(cap_c), cap_room);
            let cap_pos = pos2(inner.right() - cg.size().x, inner.top());
            let label_pos = pos2(inner.left(), inner.bottom() - lg.size().y);
            ui.painter().galley(label_pos, lg, Color32::PLACEHOLDER);
            ui.painter().galley(cap_pos, cg, Color32::PLACEHOLDER);
            ring_if_focused(ui, &resp, rect, radius::LG);
        }
        resp
    }
}

// ---------------------------------------------------------------------------
// List row

/// A list row: leading icon, title and optional caption, trailing compact
/// buttons added by `trailing`.
pub fn list_row(
    ui: &mut Ui,
    icon: Option<&'static str>,
    title: &str,
    caption: &str,
    selected: bool,
    enabled: bool,
    trailing: impl FnOnce(&mut Ui),
) -> Response {
    let p = palette(ui);
    let width = ui.available_width();
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(width, size::ROW), sense);
    resp.widget_info(|| WidgetInfo::labeled(Role::ListItem, enabled, title));
    ui.ctx()
        .accesskit_node_builder(resp.id, |n| n.set_selected(selected));
    describe(ui, resp.id, caption);
    let state = if enabled {
        Interact::of(&resp)
    } else {
        Interact::Rest
    };
    let fill = match state {
        Interact::Pressed => p.control_subtle_pressed,
        Interact::Hover => p.control_subtle_hover,
        Interact::Rest if selected => p.accent_soft,
        Interact::Rest => TRANSPARENT,
    };
    ui.painter()
        .rect_filled(rect, corner(radius::MD), c32(fill));
    let mut x = rect.left() + space::MD;
    let fg = if enabled {
        p.text_primary
    } else {
        p.text_disabled
    };
    if let Some(icon) = icon {
        icons::paint(
            ui,
            icon,
            size::ICON_SM,
            pos2(x + size::ICON_SM / 2.0, rect.center().y),
            c32(if enabled {
                p.text_secondary
            } else {
                p.text_disabled
            }),
        );
        x += size::ICON_SM + space::MD;
    }
    let tg = galley(ui, title, &typography::BODY_STRONG, c32(fg));
    if caption.is_empty() {
        paint_galley_left(ui, tg, x, rect.center().y);
    } else {
        let cg = galley(
            ui,
            caption,
            &typography::CAPTION,
            c32(if enabled {
                p.text_secondary
            } else {
                p.text_disabled
            }),
        );
        let top = rect.center().y - (tg.size().y + cg.size().y) / 2.0;
        let th = tg.size().y;
        ui.painter().galley(pos2(x, top), tg, Color32::PLACEHOLDER);
        ui.painter()
            .galley(pos2(x, top + th), cg, Color32::PLACEHOLDER);
    }
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(vec2(space::MD, 0.0)))
            .layout(Layout::right_to_left(Align::Center)),
    );
    child.spacing_mut().item_spacing.x = space::XS;
    if !enabled {
        child.disable();
    }
    trailing(&mut child);
    ring_if_focused(ui, &resp, rect, radius::MD);
    resp
}

// ---------------------------------------------------------------------------
// Empty state

/// An empty state centred in its card. Returns the response of the action
/// button when there is one.
pub fn empty_state(
    ui: &mut Ui,
    icon: &'static str,
    title: &str,
    line: &str,
    action: Option<&str>,
) -> Option<Response> {
    empty_state_with(ui, icon, title, line, action, ButtonKind::Primary)
}

/// An empty state whose button has the given kind (Refresh is secondary).
pub fn empty_state_with(
    ui: &mut Ui,
    icon: &'static str,
    title: &str,
    line: &str,
    action: Option<&str>,
    kind: ButtonKind,
) -> Option<Response> {
    let p = palette(ui);
    let mut out = None;
    let group = ui.vertical_centered(|ui| {
        ui.add_space(space::LG);
        let (r, _) = ui.allocate_exact_size(Vec2::splat(size::ICON_XL), Sense::hover());
        icons::paint(ui, icon, size::ICON_XL, r.center(), c32(p.text_secondary));
        ui.add_space(space::SM);
        ui.label(
            egui::RichText::new(title)
                .text_style(TextStyle::Name(text::BODY_STRONG.into()))
                .color(c32(p.text_primary)),
        );
        ui.label(
            egui::RichText::new(line)
                .text_style(TextStyle::Name(text::CAPTION.into()))
                .color(c32(p.text_secondary)),
        );
        if let Some(a) = action {
            ui.add_space(space::MD);
            let b = match kind {
                ButtonKind::Primary => Button::primary(a),
                ButtonKind::Subtle => Button::subtle(a),
                _ => Button::secondary(a),
            };
            out = Some(b.show(ui));
        }
        ui.add_space(space::LG);
    });
    let name = format!("{title}. {line}");
    group
        .response
        .widget_info(|| WidgetInfo::labeled(Role::Group, true, &name));
    out
}

// ---------------------------------------------------------------------------
// Info bar and toast

/// The status of an info bar or a toast.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Info,
    Success,
    Warning,
    Error,
}

impl Severity {
    /// The filled status icon.
    pub fn icon(self) -> &'static str {
        match self {
            Severity::Info => "info-filled",
            Severity::Success => "check-filled",
            Severity::Warning => "warning-filled",
            Severity::Error => "error-filled",
        }
    }

    /// (status colour, soft fill)
    pub fn colors(self, p: &Palette) -> (Color, Color) {
        match self {
            Severity::Info => (p.status_info, p.status_info_soft),
            Severity::Success => (p.status_success, p.status_success_soft),
            Severity::Warning => (p.status_warning, p.status_warning_soft),
            Severity::Error => (p.status_error, p.status_error_soft),
        }
    }

    /// Errors are alerts; the others are polite status messages.
    pub fn role(self) -> Role {
        match self {
            Severity::Error => Role::Alert,
            _ => Role::Status,
        }
    }
}

/// What the person did with an info bar or a toast this frame.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MessageResponse {
    pub action: bool,
    pub closed: bool,
}

fn message_body(
    ui: &mut Ui,
    severity: Severity,
    title: &str,
    message: &str,
    action: Option<&str>,
    closable: bool,
) -> MessageResponse {
    let p = palette(ui);
    let (status, _) = severity.colors(&p);
    let mut out = MessageResponse::default();
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(size::ICON, size::ICON), Sense::hover());
        icons::paint(ui, severity.icon(), size::ICON, r.center(), c32(status));
        let reserve = if action.is_some() {
            size::BUTTON_MIN_WIDTH + space::SM
        } else {
            0.0
        } + if closable {
            size::CONTROL_COMPACT + space::SM
        } else {
            0.0
        };
        ui.vertical(|ui| {
            ui.set_max_width((ui.available_width() - reserve).max(80.0));
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.label(
                egui::RichText::new(title)
                    .text_style(TextStyle::Name(text::BODY_STRONG.into()))
                    .color(c32(status)),
            );
            if !message.is_empty() {
                ui.label(egui::RichText::new(message).color(c32(p.text_primary)));
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if closable && Button::icon("close", "Close").compact().show(ui).clicked() {
                out.closed = true;
            }
            if let Some(a) = action {
                if Button::secondary(a).show(ui).clicked() {
                    out.action = true;
                }
            }
        });
    });
    out
}

/// An info bar: full width of its card, soft status fill, status icon, title,
/// message, optional action button and close.
pub fn info_bar(
    ui: &mut Ui,
    severity: Severity,
    title: &str,
    message: &str,
    action: Option<&str>,
    closable: bool,
) -> MessageResponse {
    let p = palette(ui);
    let (_, soft) = severity.colors(&p);
    let mut out = MessageResponse::default();
    let frame = egui::Frame::new()
        .fill(c32(soft))
        .corner_radius(corner(radius::MD))
        .inner_margin(Margin::symmetric(space::MD as i8, space::SM as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            out = message_body(ui, severity, title, message, action, closable);
        });
    announce(ui, frame.response.id, severity, title, message);
    out
}

fn announce(ui: &Ui, id: Id, severity: Severity, title: &str, message: &str) {
    let name = if message.is_empty() {
        title.to_owned()
    } else {
        format!("{title}. {message}")
    };
    ui.ctx().accesskit_node_builder(id, |n| {
        n.set_role(severity.role());
        n.set_label(name);
        n.set_live(if severity == Severity::Error {
            accesskit::Live::Assertive
        } else {
            accesskit::Live::Polite
        });
    });
}

/// A toast card as drawn inside a toast window: `size.toast-width` wide,
/// `radius.xl`, `elevation.3`. It never takes focus.
pub fn toast(ui: &mut Ui, toast: &Toast) -> MessageResponse {
    let p = palette(ui);
    let t = theme(ui.ctx());
    let mut out = MessageResponse::default();
    let frame = egui::Frame::new()
        .fill(c32(p.surface_card))
        .stroke(Stroke::new(size::STROKE, c32(p.stroke_card)))
        .corner_radius(corner(radius::XL))
        .shadow(shadow(&t, &elevation::LEVEL_3))
        .inner_margin(Margin::same(space::LG as i8))
        .show(ui, |ui| {
            ui.set_width(size::TOAST_WIDTH - 2.0 * space::LG);
            out = message_body(
                ui,
                toast.severity,
                &toast.title,
                &toast.line,
                toast.action.as_deref(),
                true,
            );
        });
    announce(
        ui,
        frame.response.id,
        toast.severity,
        &toast.title,
        &toast.line,
    );
    out
}

/// One toast message.
#[derive(Debug, Clone, PartialEq)]
pub struct Toast {
    pub severity: Severity,
    pub title: String,
    pub line: String,
    pub action: Option<String>,
}

/// How long a toast shows (errors stay until closed).
pub const TOAST_SECONDS: f64 = 4.0;
/// Toasts shown at once; older ones leave first.
pub const TOAST_STACK: usize = 3;

/// The toasts on screen: at most [`TOAST_STACK`], each for [`TOAST_SECONDS`]
/// except errors, the timer paused while the pointer is over a toast.
#[derive(Debug, Default, Clone)]
pub struct ToastQueue {
    /// (toast, seconds shown so far)
    items: Vec<(Toast, f64)>,
}

impl ToastQueue {
    pub fn push(&mut self, toast: Toast) {
        self.items.push((toast, 0.0));
        while self.items.len() > TOAST_STACK {
            self.items.remove(0);
        }
    }

    /// Advances the timers by `dt` seconds unless `hovered`.
    pub fn tick(&mut self, dt: f64, hovered: bool) {
        if hovered {
            return;
        }
        for (_, shown) in &mut self.items {
            *shown += dt;
        }
        self.items
            .retain(|(t, shown)| t.severity == Severity::Error || *shown < TOAST_SECONDS);
    }

    pub fn close(&mut self, index: usize) {
        if index < self.items.len() {
            self.items.remove(index);
        }
    }

    pub fn toasts(&self) -> impl Iterator<Item = &Toast> {
        self.items.iter().map(|(t, _)| t)
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

// ---------------------------------------------------------------------------
// Keycap and hotkey capture

/// A keycap: `size.keycap` high, `radius.sm`, `color.surface.soft`.
pub fn keycap(ui: &mut Ui, key: &str) -> Response {
    let p = palette(ui);
    let g = galley(ui, key, &typography::KEYCAP, c32(p.text_primary));
    let w = (g.size().x + 2.0 * space::SM).max(size::KEYCAP);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, size::KEYCAP), Sense::hover());
    ui.painter().rect(
        rect,
        corner(radius::SM),
        c32(p.surface_soft),
        Stroke::new(size::STROKE, c32(p.stroke_control)),
        StrokeKind::Inside,
    );
    let pos = rect.center() - g.size() / 2.0;
    ui.painter().galley(pos, g, Color32::PLACEHOLDER);
    resp
}

/// The hotkey capture model: the saved combination, capture mode and the
/// error line. Pure; the widget feeds it keys.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HotkeyCapture {
    /// The saved combination in canonical form, empty when cleared.
    pub value: String,
    pub capturing: bool,
    pub error: Option<String>,
}

/// What a key did to a [`HotkeyCapture`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureEvent {
    /// Nothing changed (not capturing, or a modifier alone).
    None,
    /// Capture ended without a change (Esc).
    Cancelled,
    /// The hotkey was cleared (Backspace).
    Cleared,
    /// A new valid combination to save and register.
    Changed(String),
    /// The combination was refused; the error line says why.
    Rejected,
}

/// The modifier keys held with a key.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Mods {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
}

impl HotkeyCapture {
    pub fn new(value: &str) -> Self {
        Self {
            value: value.to_owned(),
            capturing: false,
            error: None,
        }
    }

    pub fn start(&mut self) {
        self.capturing = true;
        self.error = None;
    }

    /// A key pressed in capture mode. `key` is the key name of the hotkey
    /// text (`P`, `F9`, `Space`); `others` are the other features' hotkeys
    /// with their feature names, so a conflict names the feature.
    pub fn key(&mut self, key: &str, mods: Mods, others: &[(&str, &str)]) -> CaptureEvent {
        if !self.capturing {
            return CaptureEvent::None;
        }
        let plain = !(mods.ctrl || mods.alt || mods.shift || mods.win);
        match key {
            "Escape" => {
                self.capturing = false;
                return CaptureEvent::Cancelled;
            }
            "Backspace" if plain => {
                self.capturing = false;
                self.value.clear();
                self.error = None;
                return CaptureEvent::Cleared;
            }
            _ => {}
        }
        let mut parts = Vec::new();
        for (on, name) in [
            (mods.ctrl, "Ctrl"),
            (mods.alt, "Alt"),
            (mods.shift, "Shift"),
            (mods.win, "Win"),
        ] {
            if on {
                parts.push(name);
            }
        }
        parts.push(key);
        match hotkey::validate_named(&parts.join("+"), others) {
            Ok(h) => {
                self.capturing = false;
                self.error = None;
                self.value = h.canonical();
                CaptureEvent::Changed(self.value.clone())
            }
            Err(e) => {
                self.error = Some(capitalize(&e));
                CaptureEvent::Rejected
            }
        }
    }

    /// Windows refused to register the saved combination.
    pub fn refused(&mut self, reason: &str) {
        self.error = Some(capitalize(reason));
    }
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// The hotkey text name of an egui key, `None` for keys a hotkey cannot use.
pub fn key_name(key: Key) -> Option<String> {
    let name = key.name();
    let named = match key {
        Key::Escape => "Escape",
        Key::Backspace => "Backspace",
        Key::Space => "Space",
        Key::Enter => "Enter",
        Key::Tab => "Tab",
        Key::Insert => "Insert",
        Key::Delete => "Delete",
        Key::Home => "Home",
        Key::End => "End",
        Key::PageUp => "PageUp",
        Key::PageDown => "PageDown",
        Key::ArrowLeft => "Left",
        Key::ArrowRight => "Right",
        Key::ArrowUp => "Up",
        Key::ArrowDown => "Down",
        _ => "",
    };
    if !named.is_empty() {
        return Some(named.to_owned());
    }
    let single = name.len() == 1 && name.chars().all(|c| c.is_ascii_alphanumeric());
    let function = name.len() >= 2
        && name.starts_with('F')
        && name[1..]
            .parse::<u32>()
            .is_ok_and(|n| (1..=24).contains(&n));
    (single || function).then(|| name.to_ascii_uppercase())
}

/// The hotkey capture control for `feature`. While capturing it takes every
/// key (Tab and Esc too); Esc cancels and Backspace clears. Returns the
/// control and the event of this frame.
pub fn hotkey_capture(
    ui: &mut Ui,
    state: &mut HotkeyCapture,
    feature: &str,
    others: &[(&str, &str)],
    enabled: bool,
) -> (Response, CaptureEvent) {
    let out = hotkey_capture_box(ui, state, feature, others, enabled, false);
    if let Some(err) = &state.error {
        error_line(ui, err);
    }
    out
}

/// The capture control without its error line, for rows that place the line
/// themselves. `refused` draws the error border for a problem the caller
/// reports, such as Windows refusing the saved combination.
pub fn hotkey_capture_box(
    ui: &mut Ui,
    state: &mut HotkeyCapture,
    feature: &str,
    others: &[(&str, &str)],
    enabled: bool,
    refused: bool,
) -> (Response, CaptureEvent) {
    let p = palette(ui);
    let mut event = CaptureEvent::None;
    let width = 240.0f32.min(ui.available_width());
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(width, size::CONTROL), sense);
    let name = format!("Change hotkey for {feature}");
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, &name));
    let description = if state.capturing {
        "Press a combination".to_owned()
    } else if state.value.is_empty() {
        "Not set".to_owned()
    } else {
        state.value.clone()
    };
    describe(ui, resp.id, &description);
    if resp.clicked() && !state.capturing {
        state.start();
        resp.request_focus();
    }
    if state.capturing {
        let window_left = ui.input(|i| {
            i.events
                .iter()
                .any(|e| matches!(e, Event::WindowFocused(false)))
        });
        let elsewhere = ui.memory(|m| m.focused().is_some_and(|id| id != resp.id));
        if !resp.clicked() && (window_left || elsewhere || !holds_focus(&resp)) {
            // Focus moved to another control or the person left the window:
            // leave capture mode.
            state.capturing = false;
            event = CaptureEvent::Cancelled;
        } else {
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(
                    resp.id,
                    EventFilter {
                        tab: true,
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        escape: true,
                    },
                )
            });
            let presses: Vec<(Key, egui::Modifiers)> = ui.input(|i| {
                i.events
                    .iter()
                    .filter_map(|e| match e {
                        Event::Key {
                            key,
                            pressed: true,
                            repeat: false,
                            modifiers,
                            ..
                        } => Some((*key, *modifiers)),
                        _ => None,
                    })
                    .collect()
            });
            for (key, m) in presses {
                if let Some(name) = key_name(key) {
                    let mods = Mods {
                        ctrl: m.ctrl,
                        alt: m.alt,
                        shift: m.shift,
                        win: false,
                    };
                    let e = state.key(&name, mods, others);
                    if e != CaptureEvent::None {
                        event = e;
                    }
                }
            }
        }
    }
    if ui.is_rect_visible(rect) {
        let border = if state.error.is_some() || (refused && !state.capturing) {
            Stroke::new(size::STROKE, c32(p.status_error))
        } else if state.capturing {
            Stroke::new(2.0, c32(p.accent_default))
        } else {
            Stroke::new(size::STROKE, c32(p.stroke_control))
        };
        let fill = if enabled {
            p.control_fill
        } else {
            p.control_fill_disabled
        };
        ui.painter().rect(
            rect,
            corner(radius::MD),
            c32(fill),
            border,
            StrokeKind::Inside,
        );
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect.shrink2(vec2(space::SM, 0.0)))
                .layout(Layout::left_to_right(Align::Center)),
        );
        child.spacing_mut().item_spacing.x = space::XS;
        if state.capturing {
            child.label(egui::RichText::new("Press a combination").color(c32(p.text_secondary)));
        } else if state.value.is_empty() {
            child.label(egui::RichText::new("Not set").color(c32(p.text_secondary)));
        } else {
            for part in state.value.split('+') {
                keycap(&mut child, part);
            }
        }
        let edit = if state.capturing {
            "Esc to cancel"
        } else {
            "Edit"
        };
        let g = galley(
            ui,
            edit,
            &typography::CAPTION,
            c32(if enabled {
                p.text_secondary
            } else {
                p.text_disabled
            }),
        );
        let pos = pos2(
            rect.right() - space::SM - g.size().x,
            rect.center().y - g.size().y / 2.0,
        );
        ui.painter().galley(pos, g, Color32::PLACEHOLDER);
        ring_if_focused(ui, &resp, rect, radius::MD);
    }
    (resp, event)
}

/// The error line under a field: error icon and the message in the error
/// colour.
pub fn error_line(ui: &mut Ui, message: &str) -> Response {
    let p = palette(ui);
    let c = c32(p.status_error);
    let inner = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = space::XS;
        let (r, _) = ui.allocate_exact_size(Vec2::splat(size::ICON_SM), Sense::hover());
        icons::paint(ui, "error", size::ICON_SM, r.center(), c);
        ui.label(
            egui::RichText::new(message)
                .text_style(TextStyle::Name(text::CAPTION.into()))
                .color(c),
        );
    });
    inner
        .response
        .widget_info(|| WidgetInfo::labeled(Role::Label, true, message));
    inner.response
}

// ---------------------------------------------------------------------------
// Text box

/// A text box with the row title as name: `color.stroke.control-strong`
/// bottom edge, a 2 point accent edge with focus, an error border and line
/// when `error` is set.
pub fn text_box(
    ui: &mut Ui,
    value: &mut String,
    name: &str,
    hint: &str,
    error: Option<&str>,
    width: f32,
) -> Response {
    let p = palette(ui);
    let edit = egui::TextEdit::singleline(value)
        .hint_text(hint)
        .desired_width(width - 2.0 * space::SM)
        .min_size(vec2(width - 2.0 * space::SM, typography::BODY.line))
        .frame(
            egui::Frame::new()
                .fill(c32(p.control_fill))
                .stroke(Stroke::new(
                    size::STROKE,
                    c32(if error.is_some() {
                        p.status_error
                    } else {
                        p.stroke_control
                    }),
                ))
                .corner_radius(corner(radius::MD))
                .inner_margin(Margin::symmetric(
                    space::SM as i8,
                    ((size::CONTROL - typography::BODY.line) / 2.0) as i8,
                )),
        );
    let resp = ui.add(edit);
    ui.ctx()
        .accesskit_node_builder(resp.id, |n| n.set_label(name.to_owned()));
    let r = resp.rect;
    let (w, c) = if holds_focus(&resp) {
        (2.0, p.accent_default)
    } else if error.is_some() {
        (size::STROKE, p.status_error)
    } else {
        (size::STROKE, p.stroke_control_strong)
    };
    let edge = Rect::from_min_max(
        pos2(r.left() + radius::MD / 2.0, r.bottom() - w),
        pos2(r.right() - radius::MD / 2.0, r.bottom()),
    );
    ui.painter().rect_filled(edge, CornerRadius::ZERO, c32(c));
    if let Some(e) = error {
        error_line(ui, e);
    }
    resp
}

// ---------------------------------------------------------------------------
// Dialog

/// How a dialog was closed this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogResult {
    Open,
    Primary,
    /// The secondary button or Esc.
    Secondary,
}

/// A modal dialog over the scrim: title, body, primary button left of the
/// secondary one, both right aligned. Focus stays inside; Esc is the
/// secondary action. `busy` shows the primary button busy.
#[allow(clippy::too_many_arguments)]
pub fn dialog(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    wide: bool,
    primary: &str,
    secondary: &str,
    busy: bool,
    body: impl FnOnce(&mut Ui),
) -> DialogResult {
    dialog_with(ctx, id, title, wide, primary, true, secondary, busy, body)
}

/// [`dialog`] with a primary button that may be disabled, for forms that
/// are not complete yet.
#[allow(clippy::too_many_arguments)]
pub fn dialog_with(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    wide: bool,
    primary: &str,
    primary_enabled: bool,
    secondary: &str,
    busy: bool,
    body: impl FnOnce(&mut Ui),
) -> DialogResult {
    let t = theme(ctx);
    let p = t.palette;
    let width = if wide {
        size::DIALOG_WIDTH_WIDE
    } else {
        size::DIALOG_WIDTH
    };
    let frame = egui::Frame::new()
        .fill(c32(p.surface_card))
        .stroke(Stroke::new(size::STROKE, c32(p.stroke_card)))
        .corner_radius(corner(radius::XL))
        .shadow(shadow(&t, &elevation::LEVEL_4))
        .inner_margin(Margin::same(space::XL as i8));
    let mut result = DialogResult::Open;
    let modal = egui::Modal::new(Id::unique(id))
        .frame(frame)
        .backdrop_color(c32(p.scrim))
        .show(ctx, |ui| {
            ui.set_width(width - 2.0 * space::XL);
            ui.ctx().accesskit_node_builder(ui.scope_id(), |n| {
                n.set_role(Role::Dialog);
                n.set_label(title.to_owned());
                n.set_modal();
            });
            ui.label(
                egui::RichText::new(title)
                    .text_style(TextStyle::Name(text::SUBTITLE.into()))
                    .color(c32(p.text_primary)),
            );
            ui.add_space(space::MD);
            body(ui);
            ui.add_space(space::XL);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if Button::secondary(secondary).show(ui).clicked() {
                    result = DialogResult::Secondary;
                }
                if Button::primary(primary)
                    .enabled(primary_enabled)
                    .busy(busy)
                    .show(ui)
                    .clicked()
                {
                    result = DialogResult::Primary;
                }
            });
        });
    if result == DialogResult::Open && modal.should_close() {
        result = DialogResult::Secondary;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use displaywise_platform::tokens;

    #[test]
    fn button_states_use_the_state_tokens() {
        let p = tokens::LIGHT;
        let rest = button_paint(&p, ButtonKind::Primary, Interact::Rest, true);
        assert_eq!((rest.fill, rest.text), (p.accent_default, p.text_on_accent));
        assert_eq!(
            button_paint(&p, ButtonKind::Primary, Interact::Hover, true).fill,
            p.accent_hover
        );
        assert_eq!(
            button_paint(&p, ButtonKind::Primary, Interact::Pressed, true).fill,
            p.accent_pressed
        );
        let off = button_paint(&p, ButtonKind::Primary, Interact::Hover, false);
        assert_eq!((off.fill, off.text), (p.accent_disabled, p.text_disabled));
        let sec = button_paint(&p, ButtonKind::Secondary, Interact::Pressed, true);
        assert_eq!(
            (sec.fill, sec.text),
            (p.control_fill_pressed, p.text_secondary)
        );
        assert_eq!(sec.stroke, Some(p.stroke_control));
        assert_eq!(
            button_paint(&p, ButtonKind::Subtle, Interact::Rest, true)
                .fill
                .a,
            0
        );
        assert_eq!(
            button_paint(&p, ButtonKind::Subtle, Interact::Hover, true).fill,
            p.control_subtle_hover
        );
    }

    #[test]
    fn toggle_states_and_the_pressed_thumb() {
        let p = tokens::DARK;
        let on = toggle_paint(&p, true, Interact::Rest, true);
        assert_eq!(
            (on.track, on.thumb, on.thumb_size),
            (p.accent_default, p.text_on_accent, 14.0)
        );
        let off = toggle_paint(&p, false, Interact::Rest, true);
        assert_eq!(
            (off.border, off.thumb_size),
            (Some(p.control_toggle_off), 12.0)
        );
        assert_eq!(
            toggle_paint(&p, false, Interact::Pressed, true).thumb_size,
            15.0
        );
        assert_eq!(
            toggle_paint(&p, true, Interact::Pressed, false).thumb_size,
            14.0
        );
        assert_eq!(
            toggle_paint(&p, false, Interact::Rest, false).thumb,
            p.text_disabled
        );
    }

    #[test]
    fn tiles_light_up_when_on_and_grey_out_when_unusable() {
        let p = tokens::LIGHT;
        assert_eq!(
            tile_paint(&p, true, Interact::Rest, true).0,
            p.accent_default
        );
        assert_eq!(
            tile_paint(&p, true, Interact::Rest, true).2,
            p.text_on_accent
        );
        assert_eq!(
            tile_paint(&p, false, Interact::Hover, true).0,
            p.control_fill_hover
        );
        assert_eq!(
            tile_paint(&p, true, Interact::Rest, false).0,
            p.control_fill_disabled
        );
    }

    #[test]
    fn nav_selection_shows_the_pill_and_the_fill() {
        let p = tokens::LIGHT;
        assert_eq!(
            nav_fill(&p, true, Interact::Rest),
            (p.control_subtle_hover, Some(p.accent_default))
        );
        assert_eq!(nav_fill(&p, false, Interact::Rest).1, None);
        assert_eq!(
            nav_fill(&p, false, Interact::Pressed).0,
            p.control_subtle_pressed
        );
    }

    #[test]
    fn arrow_keys_move_the_segment_without_wrapping() {
        assert_eq!(segment_after_key(Some(1), 4, Key::ArrowRight), Some(2));
        assert_eq!(segment_after_key(Some(3), 4, Key::ArrowRight), Some(3));
        assert_eq!(segment_after_key(Some(0), 4, Key::ArrowLeft), Some(0));
        assert_eq!(segment_after_key(Some(2), 4, Key::Home), Some(0));
        assert_eq!(segment_after_key(Some(0), 4, Key::End), Some(3));
        assert_eq!(segment_after_key(None, 4, Key::ArrowDown), Some(0));
        assert_eq!(segment_after_key(None, 4, Key::A), None);
        assert_eq!(segment_after_key(Some(0), 0, Key::End), None);
    }

    #[test]
    fn severity_roles_and_icons() {
        assert_eq!(Severity::Error.role(), Role::Alert);
        assert_eq!(Severity::Warning.role(), Role::Status);
        assert_eq!(Severity::Success.icon(), "check-filled");
        let p = tokens::LIGHT;
        assert_eq!(
            Severity::Error.colors(&p),
            (p.status_error, p.status_error_soft)
        );
    }

    fn toast(sev: Severity, title: &str) -> Toast {
        Toast {
            severity: sev,
            title: title.into(),
            line: String::new(),
            action: None,
        }
    }

    #[test]
    fn toasts_stack_three_time_out_and_pause_on_hover() {
        let mut q = ToastQueue::default();
        for i in 0..4 {
            q.push(toast(Severity::Info, &format!("t{i}")));
        }
        assert_eq!(q.len(), 3);
        assert_eq!(q.toasts().next().unwrap().title, "t1");
        q.tick(3.0, false);
        q.tick(5.0, true);
        assert_eq!(q.len(), 3, "hover pauses the timer");
        q.push(toast(Severity::Error, "err"));
        assert_eq!(q.toasts().next().unwrap().title, "t2");
        q.tick(1.5, false);
        assert_eq!(q.len(), 1, "the old ones left after 4 s");
        q.tick(100.0, false);
        assert_eq!(
            q.toasts().map(|t| t.title.as_str()).collect::<Vec<_>>(),
            ["err"]
        );
        q.close(0);
        assert!(q.is_empty());
    }

    #[test]
    fn hotkey_capture_records_cancels_clears_and_names_conflicts() {
        let others = [("Quick panel", "Ctrl+Alt+P")];
        let mut c = HotkeyCapture::new("Ctrl+Alt+L");
        let ctrl_alt = Mods {
            ctrl: true,
            alt: true,
            ..Default::default()
        };
        assert_eq!(
            c.key("K", ctrl_alt, &others),
            CaptureEvent::None,
            "not capturing"
        );
        c.start();
        assert_eq!(c.key("P", ctrl_alt, &others), CaptureEvent::Rejected);
        assert_eq!(
            c.error.as_deref(),
            Some("Ctrl+Alt+P is already used by Quick panel")
        );
        assert!(c.capturing, "a refused combination keeps capture mode");
        assert_eq!(c.key("P", Mods::default(), &others), CaptureEvent::Rejected);
        assert_eq!(
            c.key("K", ctrl_alt, &others),
            CaptureEvent::Changed("Ctrl+Alt+K".into())
        );
        assert!(!c.capturing && c.error.is_none());
        c.start();
        assert_eq!(
            c.key("Escape", Mods::default(), &others),
            CaptureEvent::Cancelled
        );
        assert_eq!(c.value, "Ctrl+Alt+K");
        c.start();
        assert_eq!(
            c.key("Backspace", Mods::default(), &others),
            CaptureEvent::Cleared
        );
        assert_eq!(c.value, "");
        c.start();
        assert_eq!(
            c.key("F9", Mods::default(), &others),
            CaptureEvent::Changed("F9".into())
        );
        c.refused("the combination is taken by another program");
        assert_eq!(
            c.error.as_deref(),
            Some("The combination is taken by another program")
        );
    }

    #[test]
    fn egui_keys_map_to_hotkey_names() {
        assert_eq!(key_name(Key::P).as_deref(), Some("P"));
        assert_eq!(key_name(Key::Num7).as_deref(), Some("7"));
        assert_eq!(key_name(Key::F12).as_deref(), Some("F12"));
        assert_eq!(key_name(Key::ArrowLeft).as_deref(), Some("Left"));
        assert_eq!(key_name(Key::Escape).as_deref(), Some("Escape"));
        assert_eq!(key_name(Key::Comma), None);
    }
}
