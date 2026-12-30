//! Drawing of the quick panel onto a [`Canvas`] with per-pixel alpha: the
//! rounded body with the `elevation.3` shadow, the tiles, the display mode
//! segmented control, the group rows or the empty state, and the status line,
//! in every state (rest, hover, pressed, focus ring, on, off, disabled, busy,
//! unavailable). Colours and sizes are design tokens.
//!
//! Pure: text and icons come from functions the caller passes in, so the
//! drawing is tested without a window system.

use crate::geometry::PxRect;
use crate::panel_layout::{
    px, CellKind, ItemState, Layout, PanelItem, PanelView, StatusKind, TileView,
};
use crate::projection::ProjectionMode;
use crate::raster::{Canvas, Color, Mask, RectF};
use crate::theme::Theme;
use crate::tokens::{elevation, radius, size, space, typography, Palette, TypeStyle};

/// Produces the coverage mask of one line of text: `px` is the em size in
/// pixels and `weight` 100 to 900. The mask is as wide as the advance of the
/// text and as tall as the font's line cell (ascent plus descent), not
/// cropped to the ink, so lines of one style share a baseline.
pub type TextFn<'a> = &'a dyn Fn(&str, i32, u16) -> Mask;

/// Produces the coverage mask of an icon at a pixel size, or `None`.
pub type IconFn<'a> = &'a dyn Fn(&str, u32) -> Option<Mask>;

/// The interaction state the window adds to the view.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Look {
    /// Hover fade per control (0 to 1).
    pub hover: Vec<(PanelItem, f32)>,
    /// Press fade per control (0 to 1).
    pub press: Vec<(PanelItem, f32)>,
    /// The control with a visible focus ring.
    pub focus: Option<PanelItem>,
    /// Angle of the busy rings, in radians.
    pub spin: f32,
}

impl Look {
    fn hover_of(&self, item: PanelItem) -> f32 {
        self.hover
            .iter()
            .find(|(i, _)| *i == item)
            .map_or(0.0, |(_, v)| *v)
    }

    fn press_of(&self, item: PanelItem) -> f32 {
        self.press
            .iter()
            .find(|(i, _)| *i == item)
            .map_or(0.0, |(_, v)| *v)
    }
}

/// The text of the empty group state.
pub const EMPTY_TITLE: &str = "No app groups yet";
/// The second line of the empty group state.
pub const EMPTY_LINE: &str = "Save your open windows as a group in settings.";
/// The label of the empty state button.
pub const EMPTY_ACTION: &str = "Open App groups";
/// The name shown in the header.
pub const TITLE: &str = "DisplayWise";
/// Caption above the segmented control.
pub const MODE_LABEL: &str = "Display mode";
/// Text of the link next to the group caption.
pub const EDIT_LABEL: &str = "Edit";

/// Size in pixels of the canvas that holds the body and its shadow.
pub fn surface_size(layout: &Layout) -> (usize, usize) {
    let m = crate::panel_layout::surface_margin(layout.dpi);
    (
        (layout.width + 2 * m).max(1) as usize,
        (layout.height + 2 * m).max(1) as usize,
    )
}

/// Mixes two colours, `t` 0 gives `a`, 1 gives `b`.
pub fn mix(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color::rgba(l(a.r, b.r), l(a.g, b.g), l(a.b, b.b), l(a.a, b.a))
}

/// Fill, stroke and content colours of a control.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Paint {
    pub fill: Color,
    pub stroke: Color,
    pub text: Color,
    pub caption: Color,
}

/// The colours of a tile in a state with its hover and press fades.
pub fn tile_paint(p: &Palette, state: ItemState, hover: f32, press: f32) -> Paint {
    match state {
        ItemState::Active => Paint {
            fill: mix(
                mix(p.accent_default, p.accent_hover, hover),
                p.accent_pressed,
                press,
            ),
            stroke: mix(
                mix(p.accent_default, p.accent_hover, hover),
                p.accent_pressed,
                press,
            ),
            text: p.text_on_accent,
            caption: p.text_on_accent,
        },
        ItemState::Normal => Paint {
            fill: mix(
                mix(p.control_fill, p.control_fill_hover, hover),
                p.control_fill_pressed,
                press,
            ),
            stroke: p.stroke_control,
            text: p.control_text,
            caption: p.text_secondary,
        },
        ItemState::Disabled | ItemState::Busy | ItemState::Unavailable => Paint {
            fill: p.control_fill_disabled,
            stroke: p.stroke_control,
            text: p.text_disabled,
            caption: p.text_disabled,
        },
    }
}

/// A subtle control (icon button, segment, group row, link): no fill at rest.
pub(crate) fn subtle_fill(p: &Palette, hover: f32, press: f32) -> Color {
    let none = Color::rgba(
        p.control_subtle_hover.r,
        p.control_subtle_hover.g,
        p.control_subtle_hover.b,
        0,
    );
    mix(
        mix(none, p.control_subtle_hover, hover),
        p.control_subtle_pressed,
        press,
    )
}

pub(crate) struct Painter<'a> {
    pub(crate) canvas: Canvas,
    pub(crate) m: i32,
    pub(crate) dpi: u32,
    pub(crate) text: TextFn<'a>,
    pub(crate) icon: IconFn<'a>,
}

impl Painter<'_> {
    pub(crate) fn p(&self, v: f32) -> i32 {
        px(v, self.dpi)
    }

    pub(crate) fn pf(&self, v: f32) -> f32 {
        v * self.dpi as f32 / 96.0
    }

    /// A body rectangle in canvas coordinates.
    pub(crate) fn r(&self, r: PxRect) -> RectF {
        RectF::new(
            (r.left + self.m) as f32,
            (r.top + self.m) as f32,
            (r.right + self.m) as f32,
            (r.bottom + self.m) as f32,
        )
    }

    pub(crate) fn style_px(&self, style: TypeStyle) -> (i32, i32) {
        (self.p(style.size), self.p(style.line))
    }

    /// The text cut with an ellipsis to `max` pixels.
    pub(crate) fn fit(&self, text: &str, size: i32, weight: u16, max: i32) -> Mask {
        let full = (self.text)(text, size, weight);
        if full.width as i32 <= max || text.is_empty() {
            return full;
        }
        let chars: Vec<char> = text.chars().collect();
        let (mut lo, mut hi) = (0usize, chars.len());
        let cut = |n: usize| {
            let s: String =
                chars[..n].iter().collect::<String>().trim_end().to_owned() + "\u{2026}";
            (self.text)(&s, size, weight)
        };
        while lo < hi {
            let mid = (lo + hi).div_ceil(2);
            if cut(mid).width as i32 <= max {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        cut(lo)
    }

    /// Draws one line of text in a style. `x` is the left edge (or the right
    /// edge with `right`), `line_top` the top of the line box.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn line(
        &mut self,
        text: &str,
        style: TypeStyle,
        x: i32,
        line_top: i32,
        max: i32,
        color: Color,
        align: Align,
    ) -> i32 {
        let (size, line) = self.style_px(style);
        let mask = self.fit(text, size, style.weight, max);
        let w = mask.width as i32;
        let left = match align {
            Align::Left => x,
            Align::Right => x - w,
            Align::Center => x - w / 2,
        };
        let top = line_top + (line - mask.height as i32) / 2;
        self.canvas
            .draw_mask(&mask, left + self.m, top + self.m, color);
        w
    }

    /// Draws an icon of `size` points with its top left corner at (x, y).
    pub(crate) fn icon(&mut self, name: &str, size_pt: f32, x: i32, y: i32, color: Color) {
        let s = self.p(size_pt).max(1) as u32;
        if let Some(mask) = (self.icon)(name, s) {
            self.canvas.draw_mask(&mask, x + self.m, y + self.m, color);
        }
    }

    /// A busy ring of `size.progress-sm` with its top left corner at (x, y).
    pub(crate) fn ring(&mut self, x: i32, y: i32, spin: f32, track: Color, color: Color) {
        let d = self.pf(size::PROGRESS_SM);
        let w = self.pf(space::XXS);
        let (cx, cy) = ((x + self.m) as f32 + d * 0.5, (y + self.m) as f32 + d * 0.5);
        let r = (d - w) * 0.5;
        let tau = std::f32::consts::TAU;
        self.canvas.arc(cx, cy, r, w, 0.0, tau, track);
        self.canvas
            .arc(cx, cy, r, w, spin - tau * 0.375, tau * 0.5, color);
    }

    /// The app mark (teal rounded square with two panes) filling `rect`.
    pub(crate) fn mark(&mut self, rect: PxRect, p: &Palette) {
        let mark = self.r(rect);
        self.canvas
            .fill_rrect(mark, self.pf(radius::MD), p.brand_default);
        let side = mark.width();
        let (bw, bh, bgap) = (side * 0.26, side * 0.58, side * 0.08);
        let bx = mark.left + (side - (2.0 * bw + bgap)) * 0.5;
        let by = mark.top + (side - bh) * 0.5;
        self.canvas
            .fill_rrect(RectF::new(bx, by, bx + bw, by + bh), bw * 0.22, p.brand_on);
        self.canvas.fill_rrect(
            RectF::new(bx + bw + bgap, by, bx + 2.0 * bw + bgap, by + bh),
            bw * 0.22,
            p.brand_on.faded(0.55),
        );
    }

    /// The two-ring keyboard focus outline around a rectangle.
    pub(crate) fn focus_ring(&mut self, rect: PxRect, radius_pt: f32, p: &Palette) {
        let r = self.r(rect);
        let inner = self.pf(size::FOCUS_RING_INNER).max(1.0).round();
        let outer = self.pf(size::FOCUS_RING).max(1.0).round();
        let rad = self.pf(radius_pt);
        self.canvas.glow_rrect(r, rad, inner, p.focus_inner);
        self.canvas
            .glow_rrect(r.grow(inner), rad + inner, outer, p.focus_outer);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Align {
    Left,
    Right,
    Center,
}

fn mode_icon(mode: ProjectionMode) -> &'static str {
    match mode {
        ProjectionMode::PcScreenOnly => "mode-pc-only",
        ProjectionMode::Duplicate => "mode-duplicate",
        ProjectionMode::Extend => "mode-extend",
        ProjectionMode::SecondScreenOnly => "mode-second-only",
    }
}

/// Draws the panel. The canvas has the [`surface_size`]; the body sits at
/// the shadow margin from its top left corner.
pub fn render(
    layout: &Layout,
    view: &PanelView,
    look: &Look,
    theme: &Theme,
    text: TextFn,
    icon: IconFn,
) -> Canvas {
    let (cw, ch) = surface_size(layout);
    let m = crate::panel_layout::surface_margin(layout.dpi);
    let mut d = Painter {
        canvas: Canvas::new(cw, ch),
        m,
        dpi: layout.dpi,
        text,
        icon,
    };
    let p = theme.palette;
    let body = d.r(layout.body());
    let r_xl = d.pf(radius::XL);
    let stroke = d.pf(size::STROKE).max(1.0).round();

    // Shadow (outermost layer first), then the body.
    for layer in theme.shadows(&elevation::LEVEL_3).iter().rev() {
        d.canvas
            .shadow_rrect(body, r_xl, d.pf(layer.y), d.pf(layer.blur), layer.color);
    }
    d.canvas.fill_rrect(body, r_xl, p.surface_card);

    // Header: the mark, the name.
    d.mark(layout.mark, &p);
    let (_, body_line) = d.style_px(typography::BODY_STRONG);
    let title_top = layout.title.top + (layout.title.height() - body_line) / 2;
    d.line(
        TITLE,
        typography::BODY_STRONG,
        layout.title.left,
        title_top,
        layout.title.width(),
        p.text_primary,
        Align::Left,
    );

    // Captions.
    let caption_strong = TypeStyle {
        weight: typography::BODY_STRONG.weight,
        ..typography::CAPTION
    };
    let xs = d.p(space::XS);
    d.line(
        MODE_LABEL,
        caption_strong,
        layout.mode_label.left + xs,
        layout.mode_label.top,
        layout.mode_label.width(),
        p.text_secondary,
        Align::Left,
    );
    d.line(
        &view.groups_label,
        caption_strong,
        layout.groups_label.left + xs,
        layout.groups_label.top,
        layout.groups_label.width() - d.p(crate::panel_layout::EDIT_LINK_WIDTH),
        p.text_secondary,
        Align::Left,
    );

    // The segmented control frame.
    let seg = d.r(layout.segmented);
    d.canvas.fill_rrect(seg, d.pf(radius::MD), p.control_fill);
    d.canvas
        .stroke_rrect(seg, d.pf(radius::MD), stroke, p.stroke_control);

    // The empty state card.
    if let Some(card) = layout.empty {
        let r = d.r(card);
        d.canvas.fill_rrect(r, d.pf(radius::LG), p.surface_card);
        d.canvas
            .stroke_rrect(r, d.pf(radius::LG), stroke, p.stroke_card);
        let cx = (card.left + card.right) / 2;
        let icon_px = d.p(size::ICON_XL);
        let mut y = card.top + d.p(space::XL);
        d.icon(
            "app-group",
            size::ICON_XL,
            cx - icon_px / 2,
            y,
            p.text_secondary,
        );
        y += icon_px + d.p(space::SM) + d.p(space::XS);
        let max = card.width() - 2 * d.p(space::LG);
        d.line(
            EMPTY_TITLE,
            typography::BODY_STRONG,
            cx,
            y,
            max,
            p.text_primary,
            Align::Center,
        );
        y += d.p(typography::BODY_STRONG.line) + d.p(space::XS);
        d.line(
            EMPTY_LINE,
            typography::CAPTION,
            cx,
            y,
            max,
            p.text_secondary,
            Align::Center,
        );
    }

    // Status line.
    if let Some(status) = layout.status {
        let r = d.r(status);
        if view.status_kind == StatusKind::Error {
            d.canvas
                .fill_rect_in_rrect(r, body, r_xl, p.status_error_soft);
        }
        let line = RectF::new(r.left, r.top, r.right, r.top + stroke);
        d.canvas
            .fill_rect_in_rrect(line, body, r_xl, p.stroke_divider);
        let pad = d.p(space::LG);
        let icon_px = d.p(size::ICON_SM);
        let ix = status.left + pad;
        let iy = status.top + (status.height() - icon_px) / 2;
        let color = match view.status_kind {
            StatusKind::Error => p.status_error,
            _ => p.text_secondary,
        };
        match view.status_kind {
            StatusKind::Busy => d.ring(ix, iy, look.spin, p.accent_soft, p.accent_default),
            StatusKind::Error => d.icon("error-filled", size::ICON_SM, ix, iy, color),
            StatusKind::Info => d.icon("info", size::ICON_SM, ix, iy, color),
        }
        let tx = ix + icon_px + d.p(space::SM);
        let max = status.right - pad - tx;
        draw_status_text(&mut d, &view.status, tx, status, max, color);
    }

    // Cells.
    for cell in &layout.cells {
        let hover = if cell.state.pressable() {
            look.hover_of(cell.item)
        } else {
            0.0
        };
        let press = if cell.state.pressable() {
            look.press_of(cell.item)
        } else {
            0.0
        };
        let rect = d.r(cell.rect);
        let focus_radius;
        match cell.kind {
            CellKind::Settings => {
                focus_radius = radius::MD;
                d.canvas
                    .fill_rrect(rect, d.pf(radius::MD), subtle_fill(&p, hover, press));
                let s = d.p(size::ICON);
                let x = (cell.rect.left + cell.rect.right - s) / 2;
                let y = (cell.rect.top + cell.rect.bottom - s) / 2;
                d.icon("settings", size::ICON, x, y, p.text_primary);
            }
            CellKind::Tile(i) => {
                focus_radius = radius::LG;
                draw_tile(
                    &mut d,
                    &p,
                    cell.rect,
                    &view.tiles[i],
                    hover,
                    press,
                    look.spin,
                );
            }
            CellKind::Segment(i) => {
                focus_radius = radius::SM;
                let mode = ProjectionMode::ALL[i];
                let selected = view.mode == Some(mode);
                let disabled = cell.state == ItemState::Disabled;
                let fill = if selected {
                    mix(
                        mix(p.accent_default, p.accent_hover, hover),
                        p.accent_pressed,
                        press,
                    )
                } else {
                    subtle_fill(&p, hover, press)
                };
                let fg = if selected {
                    p.text_on_accent
                } else if disabled {
                    p.text_disabled
                } else {
                    p.control_text
                };
                d.canvas.fill_rrect(rect, d.pf(radius::SM), fill);
                let s = d.p(size::ICON_LG);
                let cx = (cell.rect.left + cell.rect.right) / 2;
                let top = cell.rect.top + d.p(space::SM);
                d.icon(mode_icon(mode), size::ICON_LG, cx - s / 2, top, fg);
                d.line(
                    mode.label(),
                    typography::CAPTION,
                    cx,
                    top + s + d.p(space::XXS),
                    cell.rect.width() - 2 * d.p(space::XXS),
                    fg,
                    Align::Center,
                );
            }
            CellKind::EditLink => {
                focus_radius = radius::SM;
                d.canvas
                    .fill_rrect(rect, d.pf(radius::SM), subtle_fill(&p, hover, press));
                let mid = (layout.groups_label.top + layout.groups_label.bottom) / 2;
                let (_, line) = d.style_px(typography::CAPTION);
                d.line(
                    EDIT_LABEL,
                    typography::CAPTION,
                    cell.rect.right - xs,
                    mid - line / 2,
                    cell.rect.width(),
                    p.text_link,
                    Align::Right,
                );
            }
            CellKind::Group(i) => {
                focus_radius = radius::MD;
                draw_group(
                    &mut d,
                    &p,
                    cell.rect,
                    &view.groups[i],
                    hover,
                    press,
                    look.spin,
                );
            }
            CellKind::EmptyAction => {
                focus_radius = radius::MD;
                let fill = mix(
                    mix(p.control_fill, p.control_fill_hover, hover),
                    p.control_fill_pressed,
                    press,
                );
                d.canvas.fill_rrect(rect, d.pf(radius::MD), fill);
                d.canvas
                    .stroke_rrect(rect, d.pf(radius::MD), stroke, p.stroke_control);
                let fg = mix(p.control_text, p.text_secondary, press);
                let (_, line) = d.style_px(typography::BODY);
                d.line(
                    EMPTY_ACTION,
                    typography::BODY,
                    (cell.rect.left + cell.rect.right) / 2,
                    cell.rect.top + (cell.rect.height() - line) / 2,
                    cell.rect.width() - 2 * d.p(space::MD),
                    fg,
                    Align::Center,
                );
            }
        }
        if look.focus == Some(cell.item) {
            d.focus_ring(cell.rect, focus_radius, &p);
        }
    }

    // The border goes last so the status fill stays inside it.
    d.canvas.stroke_rrect(body, r_xl, stroke, p.stroke_card);
    d.canvas
}

/// The status text on one line, or on two lines split at a space when one
/// is not enough; the second line is cut with an ellipsis.
fn draw_status_text(d: &mut Painter, text: &str, x: i32, status: PxRect, max: i32, color: Color) {
    let style = typography::CAPTION;
    let (size, line) = d.style_px(style);
    let one = (d.text)(text, size, style.weight);
    if one.width as i32 <= max {
        d.line(
            text,
            style,
            x,
            status.top + (status.height() - line) / 2,
            max,
            color,
            Align::Left,
        );
        return;
    }
    // the longest first line that fits, split at a space
    let mut split = None;
    for (i, _) in text.match_indices(' ') {
        if (d.text)(&text[..i], size, style.weight).width as i32 <= max {
            split = Some(i);
        } else {
            break;
        }
    }
    let (first, rest) = match split {
        Some(i) => (&text[..i], text[i + 1..].trim_start()),
        None => (text, ""),
    };
    let top = status.top + (status.height() - 2 * line) / 2;
    d.line(first, style, x, top, max, color, Align::Left);
    if !rest.is_empty() {
        d.line(rest, style, x, top + line, max, color, Align::Left);
    }
}

fn draw_tile(
    d: &mut Painter,
    p: &Palette,
    rect: PxRect,
    tile: &TileView,
    hover: f32,
    press: f32,
    spin: f32,
) {
    let paint = tile_paint(p, tile.state, hover, press);
    let r = d.r(rect);
    let rad = d.pf(radius::LG);
    let stroke = d.pf(size::STROKE).max(1.0).round();
    d.canvas.fill_rrect(r, rad, paint.fill);
    d.canvas.stroke_rrect(r, rad, stroke, paint.stroke);
    let st = stroke as i32;
    let (padx, pady) = (d.p(space::MD) + st, d.p(space::SM) + st);
    let (left, top) = (rect.left + padx, rect.top + pady);
    let inner = rect.width() - 2 * padx;
    if tile.state == ItemState::Busy {
        let s = d.p(size::ICON_LG);
        let rs = d.p(size::PROGRESS_SM);
        d.ring(
            left + (s - rs) / 2,
            top + (s - rs) / 2,
            spin,
            p.accent_soft,
            p.accent_default,
        );
    } else {
        d.icon(tile.icon, size::ICON_LG, left, top, paint.text);
    }
    let icon_w = d.p(size::ICON_LG) + d.p(space::SM);
    if !tile.caption.is_empty() {
        d.line(
            &tile.caption,
            typography::CAPTION,
            rect.right - padx,
            top,
            inner - icon_w,
            paint.caption,
            Align::Right,
        );
    }
    let line = d.p(typography::BODY_STRONG.line);
    d.line(
        &tile.label,
        typography::BODY_STRONG,
        left,
        rect.bottom - pady - line,
        inner,
        paint.text,
        Align::Left,
    );
}

fn draw_group(
    d: &mut Painter,
    p: &Palette,
    rect: PxRect,
    row: &crate::panel_layout::GroupRow,
    hover: f32,
    press: f32,
    spin: f32,
) {
    let r = d.r(rect);
    d.canvas
        .fill_rrect(r, d.pf(radius::MD), subtle_fill(p, hover, press));
    let enabled = row.state.pressable() || row.state == ItemState::Busy;
    let (fg, soft) = if enabled {
        (p.text_primary, p.text_secondary)
    } else {
        (p.text_disabled, p.text_disabled)
    };
    let pad = d.p(space::MD);
    let sm = d.p(size::ICON_SM);
    let mid = (rect.top + rect.bottom) / 2;
    let x = rect.left + pad;
    d.icon("app-group", size::ICON_SM, x, mid - sm / 2, soft);
    // trailing launch button (or busy ring), `size.control-compact` square
    let b = d.p(size::CONTROL_COMPACT);
    let bx = rect.right - pad - b;
    if row.state == ItemState::Busy {
        let rs = d.p(size::PROGRESS_SM);
        d.ring(
            bx + (b - rs) / 2,
            mid - rs / 2,
            spin,
            p.accent_soft,
            p.accent_default,
        );
    } else {
        d.icon(
            "launch",
            size::ICON_SM,
            bx + (b - sm) / 2,
            mid - sm / 2,
            soft,
        );
    }
    let (_, cap_line) = d.style_px(typography::CAPTION);
    let cap_right = bx - pad;
    let cap_w = if row.caption.is_empty() {
        0
    } else {
        d.line(
            &row.caption,
            typography::CAPTION,
            cap_right,
            mid - cap_line / 2,
            rect.width() / 3,
            soft,
            Align::Right,
        )
    };
    let tx = x + sm + pad;
    let (_, line) = d.style_px(typography::BODY_STRONG);
    let max = cap_right - if cap_w > 0 { cap_w + pad } else { 0 } - tx;
    d.line(
        &row.name,
        typography::BODY_STRONG,
        tx,
        mid - line / 2,
        max,
        fg,
        Align::Left,
    );
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::panel_layout::tests::sample;
    use crate::panel_layout::{layout, SettingsPage};

    /// A fake text source: a solid block per character, half the size wide,
    /// a line cell of 4/3 of the size high.
    pub fn blocks(text: &str, size: i32, _weight: u16) -> Mask {
        let w = text.chars().count() * (size as usize / 2).max(1);
        let h = (size as usize * 4 / 3).max(1);
        Mask {
            width: w,
            height: h,
            data: vec![255; w * h],
        }
    }

    /// A fake icon source: a full square.
    pub fn squares(_name: &str, px: u32) -> Option<Mask> {
        let n = px as usize;
        Some(Mask {
            width: n,
            height: n,
            data: vec![255; n * n],
        })
    }

    fn draw(view: &PanelView, look: &Look, theme: &Theme, dpi: u32) -> (Layout, Canvas) {
        let l = layout(view, dpi);
        let c = render(&l, view, look, theme, &blocks, &squares);
        (l, c)
    }

    /// The canvas pixel at a body point.
    fn at(c: &Canvas, l: &Layout, x: i32, y: i32) -> (u8, u8, u8, u8) {
        let m = crate::panel_layout::surface_margin(l.dpi);
        c.get((x + m) as usize, (y + m) as usize).unwrap()
    }

    fn rgb(c: Color) -> (u8, u8, u8, u8) {
        (c.r, c.g, c.b, c.a)
    }

    /// A point inside a cell away from its content: just inside the bottom
    /// right corner.
    fn quiet_spot(l: &Layout, item: PanelItem) -> (i32, i32) {
        let r = l.cell(item).unwrap().rect;
        let k = px(5.0, l.dpi);
        (r.right - k - 1, r.bottom - k - 1)
    }

    fn view_with(mut f: impl FnMut(&mut PanelView)) -> PanelView {
        let mut v = sample(2, "");
        f(&mut v);
        v
    }

    #[test]
    fn the_canvas_holds_the_body_and_the_shadow() {
        for dpi in [96u32, 110, 144, 192] {
            let (l, c) = draw(&sample(2, ""), &Look::default(), &Theme::LIGHT, dpi);
            let m = crate::panel_layout::surface_margin(dpi) as usize;
            assert_eq!((c.width, c.height), surface_size(&l));
            assert_eq!(c.width, l.width as usize + 2 * m);
            assert_eq!(c.get(0, 0).unwrap().3, 0, "the corner has no ink");
            // the shadow is darker below than above
            let below = c.get(c.width / 2, m + l.height as usize + m / 3).unwrap().3;
            let above = c.get(c.width / 2, m * 2 / 3).unwrap().3;
            assert!(below > above && below > 10, "below {below} above {above}");
            // the body is opaque
            assert_eq!(at(&c, &l, l.width / 2, px(6.0, dpi)).3, 255);
        }
    }

    #[test]
    fn a_body_corner_is_round_and_its_straight_edges_are_crisp() {
        for dpi in [96u32, 120, 144, 168, 192] {
            let (l, c) = draw(&sample(2, ""), &Look::default(), &Theme::DARK, dpi);
            let card = rgb(tokens_dark().surface_card);
            let line = rgb(tokens_dark().stroke_card);
            // the top edge: one stroke of the card line, then the card
            let s = px(1.0, dpi);
            for y in 0..s {
                assert_eq!(at(&c, &l, l.width / 2, y), line, "dpi {dpi} edge row {y}");
            }
            assert_eq!(at(&c, &l, l.width / 2, s), card, "dpi {dpi} inside");
            // the corner pixel is cut by the radius
            assert!(at(&c, &l, 0, 0).3 < 255 || at(&c, &l, 0, 0) != card);
            // the left edge is crisp too
            assert_eq!(at(&c, &l, 0, l.height / 2), line);
        }
    }

    fn tokens_dark() -> Palette {
        crate::tokens::DARK
    }

    #[test]
    fn tiles_show_rest_on_disabled_hover_and_pressed_fills() {
        let p = crate::tokens::LIGHT;
        let view = sample(2, "");
        let (l, c) = draw(&view, &Look::default(), &Theme::LIGHT, 96);
        let (x, y) = quiet_spot(&l, PanelItem::ShowDesktop);
        assert_eq!(at(&c, &l, x, y), rgb(p.control_fill), "rest");
        let (x, y) = quiet_spot(&l, PanelItem::Mic);
        assert_eq!(at(&c, &l, x, y), rgb(p.accent_default), "on");
        let (x, y) = quiet_spot(&l, PanelItem::CursorLock);
        assert_eq!(at(&c, &l, x, y), rgb(p.control_fill_disabled), "disabled");

        let hover = Look {
            hover: vec![(PanelItem::ShowDesktop, 1.0), (PanelItem::Mic, 1.0)],
            ..Look::default()
        };
        let (_, c) = draw(&view, &hover, &Theme::LIGHT, 96);
        let (x, y) = quiet_spot(&l, PanelItem::ShowDesktop);
        assert_eq!(at(&c, &l, x, y), rgb(p.control_fill_hover), "hover");
        let (x, y) = quiet_spot(&l, PanelItem::Mic);
        assert_eq!(at(&c, &l, x, y), rgb(p.accent_hover), "on hover");

        let press = Look {
            press: vec![(PanelItem::ShowDesktop, 1.0)],
            hover: vec![(PanelItem::CursorLock, 1.0)],
            ..Look::default()
        };
        let (_, c) = draw(&view, &press, &Theme::LIGHT, 96);
        let (x, y) = quiet_spot(&l, PanelItem::ShowDesktop);
        assert_eq!(at(&c, &l, x, y), rgb(p.control_fill_pressed), "pressed");
        let (x, y) = quiet_spot(&l, PanelItem::CursorLock);
        assert_eq!(
            at(&c, &l, x, y),
            rgb(p.control_fill_disabled),
            "no hover on a disabled tile"
        );
    }

    #[test]
    fn a_half_faded_hover_is_between_rest_and_hover() {
        let p = crate::tokens::DARK;
        let view = sample(2, "");
        let look = Look {
            hover: vec![(PanelItem::Record, 0.5)],
            ..Look::default()
        };
        let (l, c) = draw(&view, &look, &Theme::DARK, 96);
        let (x, y) = quiet_spot(&l, PanelItem::Record);
        assert_eq!(
            at(&c, &l, x, y),
            rgb(mix(p.control_fill, p.control_fill_hover, 0.5))
        );
    }

    #[test]
    fn the_current_mode_segment_is_the_accent_and_the_others_are_plain() {
        for (theme, p) in [
            (Theme::LIGHT, crate::tokens::LIGHT),
            (Theme::DARK, crate::tokens::DARK),
        ] {
            let (l, c) = draw(&sample(2, ""), &Look::default(), &theme, 120);
            let (x, y) = quiet_spot(&l, PanelItem::Projection(ProjectionMode::Extend));
            assert_eq!(at(&c, &l, x, y), rgb(p.accent_default));
            let (x, y) = quiet_spot(&l, PanelItem::Projection(ProjectionMode::Duplicate));
            assert_eq!(at(&c, &l, x, y), rgb(p.control_fill));
            // an unknown mode selects nothing
            let unknown = view_with(|v| v.mode = None);
            let (l, c) = draw(&unknown, &Look::default(), &theme, 120);
            let (x, y) = quiet_spot(&l, PanelItem::Projection(ProjectionMode::Extend));
            assert_eq!(at(&c, &l, x, y), rgb(p.control_fill));
        }
    }

    #[test]
    fn the_focus_ring_has_an_inner_and_an_outer_ring_outside_the_control() {
        for dpi in [96u32, 144, 192] {
            let p = crate::tokens::LIGHT;
            let look = Look {
                focus: Some(PanelItem::Screenshot),
                ..Look::default()
            };
            let (l, c) = draw(&sample(2, ""), &look, &Theme::LIGHT, dpi);
            let r = l.cell(PanelItem::Screenshot).unwrap().rect;
            let x = (r.left + r.right) / 2;
            let inner = px(1.0, dpi);
            let outer = px(2.0, dpi);
            for k in 0..inner {
                assert_eq!(
                    at(&c, &l, x, r.top - 1 - k),
                    rgb(p.focus_inner),
                    "dpi {dpi}"
                );
            }
            for k in 0..outer {
                assert_eq!(
                    at(&c, &l, x, r.top - 1 - inner - k),
                    rgb(p.focus_outer),
                    "dpi {dpi}"
                );
            }
            // no ring without keyboard focus
            let (_, plain) = draw(&sample(2, ""), &Look::default(), &Theme::LIGHT, dpi);
            assert_eq!(at(&plain, &l, x, r.top - 1), rgb(p.surface_card));
        }
    }

    #[test]
    fn group_rows_are_subtle_and_light_up_on_hover() {
        let p = crate::tokens::LIGHT;
        let look = Look {
            hover: vec![(PanelItem::Group(8), 1.0)],
            ..Look::default()
        };
        let (l, c) = draw(&sample(2, ""), &look, &Theme::LIGHT, 96);
        let (x, y) = quiet_spot(&l, PanelItem::Group(7));
        assert_eq!(at(&c, &l, x, y), rgb(p.surface_card), "rest has no fill");
        let (x, y) = quiet_spot(&l, PanelItem::Group(8));
        let want = {
            let h = p.control_subtle_hover;
            let a = h.a as f32 / 255.0;
            let over = |s: u8, d: u8| (s as f32 * a + d as f32 * (1.0 - a)).round() as u8;
            (over(h.r, 255), over(h.g, 255), over(h.b, 255), 255)
        };
        let got = at(&c, &l, x, y);
        let near = |a: u8, b: u8| (a as i32 - b as i32).abs() <= 1;
        assert!(
            near(got.0, want.0) && near(got.1, want.1) && near(got.2, want.2),
            "{got:?} vs {want:?}"
        );
    }

    #[test]
    fn a_busy_group_shows_a_ring_and_disabled_rows_go_grey() {
        let p = crate::tokens::LIGHT;
        let view = view_with(|v| {
            v.groups[0].state = ItemState::Busy;
            v.groups[0].caption = "1 of 3".into();
            v.groups[1].state = ItemState::Disabled;
        });
        let (l, c) = draw(&view, &Look::default(), &Theme::LIGHT, 96);
        // the ring sits where the launch button is: some accent ink there
        let r = l.cell(PanelItem::Group(7)).unwrap().rect;
        let b = px(size::CONTROL_COMPACT, 96);
        let (bx, mid) = (r.right - 12 - b, (r.top + r.bottom) / 2);
        let accent_ink = (bx..bx + b)
            .flat_map(|x| (mid - 8..mid + 8).map(move |y| (x, y)))
            .filter(|(x, y)| {
                let q = at(&c, &l, *x, *y);
                q.1 as i32 > q.0 as i32 + 40
            })
            .count();
        assert!(accent_ink > 10, "accent ring ink {accent_ink}");
        // the disabled row's name is drawn in the disabled colour
        let r = l.cell(PanelItem::Group(8)).unwrap().rect;
        let tx = r.left + 12 + 16 + 12 + 2;
        let q = at(&c, &l, tx, (r.top + r.bottom) / 2);
        assert_eq!(q, rgb(p.text_disabled));
    }

    #[test]
    fn the_error_status_is_a_soft_red_line_with_a_divider() {
        let p = crate::tokens::LIGHT;
        let mut view = sample(0, "No microphone found");
        view.status_kind = StatusKind::Error;
        let (l, c) = draw(&view, &Look::default(), &Theme::LIGHT, 96);
        let s = l.status.unwrap();
        assert_eq!(
            at(&c, &l, s.right - 30, s.top + 20),
            rgb(p.status_error_soft)
        );
        assert_eq!(at(&c, &l, s.right - 30, s.top), rgb(p.stroke_divider));
        // the text is in the error colour
        let tx = s.left + 16 + 16 + 8 + 1;
        assert_eq!(at(&c, &l, tx, s.top + 20), rgb(p.status_error));
        // an info line has no fill
        view.status_kind = StatusKind::Info;
        let (_, c) = draw(&view, &Look::default(), &Theme::LIGHT, 96);
        assert_eq!(at(&c, &l, s.right - 30, s.top + 20), rgb(p.surface_card));
    }

    #[test]
    fn a_long_status_goes_on_two_lines_inside_its_box() {
        let mut view = sample(1, "");
        view.status = "Code: 1 of 3 placed. b.exe: timed out while waiting for its window".into();
        let (l, c) = draw(&view, &Look::default(), &Theme::LIGHT, 96);
        let s = l.status.unwrap();
        // ink in the upper and in the lower half of the line
        let ink = |y0: i32, y1: i32| {
            (s.left + 40..s.right - 16)
                .flat_map(|x| (y0..y1).map(move |y| (x, y)))
                .filter(|(x, y)| at(&c, &l, *x, *y).0 < 150)
                .count()
        };
        let mid = (s.top + s.bottom) / 2;
        assert!(ink(s.top + 2, mid) > 50 && ink(mid, s.bottom - 2) > 50);
        // nothing is drawn past the right padding
        for y in s.top + 2..s.top + 20 {
            for x in s.right - 16..s.right - 6 {
                assert!(at(&c, &l, x, y).0 > 150, "ink at {x},{y}");
            }
        }
    }

    #[test]
    fn long_labels_are_cut_inside_their_cell() {
        let view = view_with(|v| {
            v.tiles[0].label = "A very long tile label that cannot fit".into();
            v.groups[0].name = "A group with a name much longer than the row".into();
            v.groups[0].caption = "3 apps".into();
        });
        for dpi in [96u32, 144, 192] {
            let (l, c) = draw(&view, &Look::default(), &Theme::LIGHT, dpi);
            let p = crate::tokens::LIGHT;
            // the tile right padding stays clear of label ink
            let r = l.cell(PanelItem::ShowDesktop).unwrap().rect;
            let pad = px(12.0, dpi);
            let line_top = r.bottom - px(8.0, dpi) - px(20.0, dpi);
            for y in line_top..r.bottom - px(8.0, dpi) {
                for x in r.right - pad + 1..r.right - px(2.0, dpi) {
                    assert_eq!(at(&c, &l, x, y), rgb(p.control_fill), "dpi {dpi} {x},{y}");
                }
            }
            // the group name ends before the caption
            let r = l.cell(PanelItem::Group(7)).unwrap().rect;
            let mid = (r.top + r.bottom) / 2;
            let b = px(size::CONTROL_COMPACT, dpi);
            let cap_right = r.right - pad - b - pad;
            let cap_w = blocks("3 apps", px(12.0, dpi), 400).width as i32;
            let gap_x = cap_right - cap_w - pad / 2;
            assert_eq!(at(&c, &l, gap_x, mid), rgb(p.surface_card), "dpi {dpi}");
        }
    }

    #[test]
    fn the_empty_state_has_its_card_icon_and_button() {
        let p = crate::tokens::DARK;
        let (l, c) = draw(&sample(0, ""), &Look::default(), &Theme::DARK, 96);
        let card = l.empty.unwrap();
        assert_eq!(
            at(&c, &l, card.left + 4, card.top + 40),
            rgb(p.surface_card)
        );
        assert_eq!(at(&c, &l, card.left, card.top + 40), rgb(p.stroke_card));
        let cx = (card.left + card.right) / 2;
        assert_eq!(
            at(&c, &l, cx, card.top + 24 + 24),
            rgb(p.text_secondary),
            "icon"
        );
        let b = l
            .cell(PanelItem::Settings(SettingsPage::AppGroups))
            .unwrap();
        assert_eq!(b.kind, CellKind::EmptyAction);
        assert_eq!(
            at(&c, &l, b.rect.left + 3, b.rect.top + 20),
            rgb(p.control_fill)
        );
    }

    #[test]
    fn the_mark_is_teal_with_two_panes() {
        let p = crate::tokens::LIGHT;
        let (l, c) = draw(&sample(1, ""), &Look::default(), &Theme::LIGHT, 96);
        let m = l.mark;
        assert_eq!(at(&c, &l, m.left + 2, m.top + 12), rgb(p.brand_default));
        assert_eq!(at(&c, &l, m.left + 7, m.top + 12), rgb(p.brand_on));
        let second = at(&c, &l, m.left + 15, m.top + 12);
        assert!(second.0 > p.brand_default.r && second.0 < 255, "{second:?}");
    }

    #[test]
    fn a_system_accent_lights_the_tiles_and_segments() {
        let t = Theme {
            palette: crate::tokens::LIGHT_SYSTEM_SAMPLE,
            system_accent: true,
            ..Theme::LIGHT
        };
        let (l, c) = draw(&sample(1, ""), &Look::default(), &t, 96);
        let (x, y) = quiet_spot(&l, PanelItem::Mic);
        assert_eq!(at(&c, &l, x, y), rgb(t.palette.accent_default));
        // the mark keeps the brand teal
        assert_eq!(
            at(&c, &l, l.mark.left + 2, l.mark.top + 12),
            rgb(crate::tokens::LIGHT.brand_default)
        );
    }

    #[test]
    fn high_contrast_draws_no_shadow() {
        let t = Theme {
            scheme: crate::theme::Scheme::Contrast,
            palette: crate::tokens::contrast_palette(&crate::tokens::CONTRAST_DARK_SAMPLE),
            ..Theme::DARK
        };
        let (l, c) = draw(&sample(1, ""), &Look::default(), &t, 96);
        let m = crate::panel_layout::surface_margin(96) as usize;
        assert_eq!(c.get(c.width / 2, m + l.height as usize + 10).unwrap().3, 0);
    }

    #[test]
    fn a_busy_tile_replaces_its_icon_with_the_ring() {
        let view = view_with(|v| v.tiles[1].state = ItemState::Busy);
        let (l, c) = draw(&view, &Look::default(), &Theme::LIGHT, 96);
        let r = l.cell(PanelItem::Screenshot).unwrap().rect;
        // the square fake icon would fill the icon box corner; the ring does not
        let corner = at(&c, &l, r.left + 13 + 1, r.top + 9 + 1);
        assert_eq!(corner, rgb(crate::tokens::LIGHT.control_fill_disabled));
    }
}
