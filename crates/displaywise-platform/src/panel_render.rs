//! Drawing of the window switcher panel and the number badge onto a [`Canvas`].
//! Pure: the text is produced by a function the caller passes in, so the
//! drawing can be tested without a window system.

use crate::geometry::PxRect;
use crate::raster::{Canvas, Color, Mask, RectF};
use crate::switcher_panel::{scale, Hit, PanelGeometry, BADGE_H, BADGE_W};
use crate::tokens::{self, elevation, Palette, ShadowLayer};

/// Colours of one look (light or dark), following the system app mode.
/// The values come from the design tokens (`color.*` and `elevation.3`); the
/// accent is always the brand teal (`color.brand.*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    pub surface: Color,
    pub soft: Color,
    pub text: Color,
    pub line: Color,
    pub accent: Color,
    pub accent_soft: Color,
    pub on_accent: Color,
    pub box_fill: Color,
    pub box_line: Color,
    pub shadow: Color,
    pub shadow_near: Color,
    pub badge: Color,
    pub badge_text: Color,
}

impl Theme {
    /// The drag panel colours of a token palette and its `elevation.3`
    /// shadow layers (near layer first, as the tokens list them).
    pub const fn from_tokens(p: &Palette, shadows: &[ShadowLayer]) -> Theme {
        let none = Color::rgba(0, 0, 0, 0);
        let (near, far) = match shadows {
            [near, far, ..] => (near.color, far.color),
            [one] => (none, one.color),
            [] => (none, none),
        };
        Theme {
            surface: p.surface_card,
            soft: p.surface_soft,
            text: p.text_primary,
            line: p.stroke_card,
            accent: p.brand_default,
            accent_soft: p.brand_soft,
            on_accent: p.brand_on,
            box_fill: p.box_fill,
            box_line: p.box_line,
            shadow: far,
            shadow_near: near,
            badge: p.badge_fill,
            badge_text: p.badge_text,
        }
    }

    /// Light look: white cards and the teal accent.
    pub const LIGHT: Theme = Theme::from_tokens(&tokens::LIGHT, elevation::LEVEL_3.light);

    /// Dark look: dark cards and the bright teal accent.
    pub const DARK: Theme = Theme::from_tokens(&tokens::DARK, elevation::LEVEL_3.dark);

    /// The look for the system app mode.
    pub fn for_mode(light: bool) -> Theme {
        if light {
            Theme::LIGHT
        } else {
            Theme::DARK
        }
    }

    /// The look for a resolved theme; in high contrast the system colours.
    pub fn for_theme(theme: &crate::theme::Theme) -> Theme {
        Theme::from_tokens(&theme.palette, theme.shadows(&elevation::LEVEL_3))
    }

    /// The look for the `appearance.theme` setting: `System` follows the
    /// Windows app mode in `system`, light and dark are fixed. The accent stays
    /// the brand teal whatever `appearance.accent` says.
    pub fn for_setting(
        mode: crate::theme::AppMode,
        system: &dyn crate::theme::SystemValues,
    ) -> Theme {
        let prefs = crate::theme::Preferences {
            mode,
            accent: crate::theme::AccentSource::Brand,
        };
        Theme::for_theme(&crate::theme::Theme::resolve(prefs, system))
    }
}

/// What the panel shows besides its fixed shape.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PanelView {
    /// Display number of each display, by index in the display list.
    pub numbers: Vec<u32>,
    /// The target display (its button is lit).
    pub target: usize,
    /// What the cursor is over.
    pub hot: Option<Hit>,
}

/// Produces the coverage mask of a text line of the given pixel height.
pub type TextFn<'a> = &'a dyn Fn(&str, i32) -> Mask;

/// Margin around the cards for the shadow, in pixels, for a display scale.
pub fn shadow_margin(dpi: u32) -> i32 {
    (57.0 * scale(dpi)).round() as i32
}

fn rf(r: PxRect, dx: i32, dy: i32) -> RectF {
    RectF::new(
        (r.left - dx) as f32,
        (r.top - dy) as f32,
        (r.right - dx) as f32,
        (r.bottom - dy) as f32,
    )
}

/// Start and end of a rule of `width` (pixels) across the middle of
/// `start..end`, both on whole pixels. The width is rounded to whole pixels
/// (at least one) and the rule is centred as closely as the pixel grid allows.
fn rule_span(start: f32, end: f32, width: f32) -> (f32, f32) {
    let w = width.round().max(1.0);
    let s = ((start + end) * 0.5 - w * 0.5).round();
    (s, s + w)
}

/// Size in pixels of the surface that holds the panel and its shadow.
pub fn panel_surface(geom: &PanelGeometry) -> PxRect {
    let m = shadow_margin(geom.dpi);
    PxRect {
        left: geom.bounds.left - m,
        top: geom.bounds.top - m,
        right: geom.bounds.right + m,
        bottom: geom.bounds.bottom + m,
    }
}

/// Draws the panel. The canvas covers [`panel_surface`]; its top left corner is
/// the top left corner of that rectangle.
pub fn render_panel(geom: &PanelGeometry, view: &PanelView, theme: &Theme, text: TextFn) -> Canvas {
    let surface = panel_surface(geom);
    let (ox, oy) = (surface.left, surface.top);
    let mut canvas = Canvas::new(
        surface.width().max(1) as usize,
        surface.height().max(1) as usize,
    );
    let s = scale(geom.dpi);
    let radius = 16.0 * s;
    let line_w = (1.0 * s).max(1.0);
    let thick = (1.5 * s).max(1.0);

    let cards = [geom.display_card, geom.layout_card];
    for card in &cards {
        let r = rf(*card, ox, oy);
        canvas.shadow_rrect(r, radius, 13.0 * s, 34.0 * s, theme.shadow);
        canvas.shadow_rrect(r, radius, 1.0 * s, 4.0 * s, theme.shadow_near);
    }
    for card in &cards {
        let r = rf(*card, ox, oy);
        canvas.fill_rrect(r, radius, theme.surface);
        canvas.stroke_rrect(r, radius, line_w, theme.line);
    }

    // Display buttons.
    for (index, rect) in &geom.buttons {
        let r = rf(*rect, ox, oy);
        let selected = *index == view.target;
        let hovered = view.hot == Some(Hit::Display(*index));
        let br = 11.0 * s;
        if selected {
            canvas.fill_rrect(r, br, theme.accent);
        } else {
            canvas.fill_rrect(r, br, theme.soft);
            canvas.stroke_rrect(r, br, thick, theme.line);
        }
        if hovered {
            canvas.glow_rrect(r, br, 4.0 * s, theme.accent_soft);
            canvas.stroke_rrect(r, br, thick, theme.accent);
        }
        let fg = if selected {
            theme.on_accent
        } else {
            theme.text
        };
        let number = view
            .numbers
            .get(*index)
            .copied()
            .unwrap_or(*index as u32 + 1);
        let label = text(&number.to_string(), (20.0 * s).round() as i32);
        let (iw, ih, gap) = (22.0 * s, 15.0 * s, 8.0 * s);
        let total = iw + gap + label.width as f32;
        let x0 = r.left + (r.width() - total) * 0.5;
        let cy = (r.top + r.bottom) * 0.5;
        let icon = RectF::new(x0, cy - ih * 0.5, x0 + iw, cy + ih * 0.5);
        canvas.stroke_rrect(icon, 3.5 * s, thick, fg.faded(0.6));
        canvas.draw_mask(
            &label,
            (x0 + iw + gap).round() as i32,
            (cy - label.height as f32 * 0.5).round() as i32,
            fg,
        );
    }

    // Layout boxes: small screens with their regions.
    for (i, rect) in geom.boxes.iter().enumerate() {
        let r = rf(*rect, ox, oy);
        let br = 8.0 * s;
        canvas.fill_rrect(r, br, theme.box_fill);
        if let Some(Hit::Region(region)) = view.hot {
            if region.box_index() == i {
                let cell = rf(geom.region_cell(region), ox, oy);
                canvas.fill_rect_in_rrect(cell, r, br, theme.accent);
            }
        }
        // The rules inside a box sit on whole pixels so they stay crisp at
        // every scale (a 1.5 point line centred on a pixel edge would be two
        // or three half-grey pixels).
        let (vx0, vx1) = rule_span(r.left, r.right, thick);
        let (hy0, hy1) = rule_span(r.top, r.bottom, thick);
        let vertical = RectF::new(vx0, r.top, vx1, r.bottom);
        let horizontal = RectF::new(r.left, hy0, r.right, hy1);
        let rule = |canvas: &mut Canvas, line: RectF| {
            canvas.fill_rect_in_rrect(line, r, br, theme.box_line);
        };
        match i {
            0 => {
                rule(&mut canvas, vertical);
                rule(&mut canvas, horizontal);
            }
            1 => rule(&mut canvas, vertical),
            _ => rule(&mut canvas, horizontal),
        }
        canvas.stroke_rrect(r, br, thick, theme.box_line);
    }
    canvas
}

/// Draws a target preview: a rounded rectangle of the given size with a soft
/// accent fill (about 18 percent) and a 2 point accent border. The canvas is
/// exactly the preview rectangle.
pub fn render_preview(width: u32, height: u32, dpi: u32, theme: &Theme) -> Canvas {
    let s = scale(dpi);
    let mut canvas = Canvas::new(width.max(1) as usize, height.max(1) as usize);
    canvas.fill_frame(
        12.0 * s,
        (2.0 * s).max(1.0),
        theme.accent.faded(0.18),
        theme.accent,
    );
    canvas
}

/// Margin around a badge for its glow, in pixels.
pub fn badge_margin(dpi: u32) -> i32 {
    (10.0 * scale(dpi)).round() as i32
}

/// The surface that holds a badge and its glow, from the badge rectangle.
pub fn badge_surface(badge: PxRect, dpi: u32) -> PxRect {
    let m = badge_margin(dpi);
    PxRect {
        left: badge.left - m,
        top: badge.top - m,
        right: badge.right + m,
        bottom: badge.bottom + m,
    }
}

/// Draws a number badge. The canvas covers [`badge_surface`].
pub fn render_badge(number: u32, lit: bool, dpi: u32, theme: &Theme, text: TextFn) -> Canvas {
    let s = scale(dpi);
    let m = badge_margin(dpi) as f32;
    let (w, h) = (BADGE_W * s, BADGE_H * s);
    let mut canvas = Canvas::new(
        (w + 2.0 * m).round() as usize,
        (h + 2.0 * m).round() as usize,
    );
    let r = RectF::new(m, m, m + w, m + h);
    let radius = 18.0 * s;
    canvas.shadow_rrect(r, radius, 1.0 * s, 4.0 * s, theme.shadow_near);
    let fg = if lit {
        canvas.fill_rrect(r, radius, theme.accent);
        canvas.glow_rrect(r, radius, 5.0 * s, theme.accent_soft);
        theme.on_accent
    } else {
        canvas.fill_rrect(r, radius, theme.badge);
        theme.badge_text
    };
    let label = text(&number.to_string(), (52.0 * s).round() as i32);
    canvas.draw_mask(
        &label,
        (r.left + (w - label.width as f32) * 0.5).round() as i32,
        (r.top + (h - label.height as f32) * 0.5).round() as i32,
        fg,
    );
    canvas
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::switcher_panel::{panel_geometry, DisplayArea, Region};

    /// A fake text source: a solid block per character.
    fn blocks(text: &str, height: i32) -> Mask {
        let w = text.chars().count() * (height as usize / 2).max(1);
        Mask {
            width: w,
            height: height.max(1) as usize,
            data: vec![255; w * height.max(1) as usize],
        }
    }

    fn areas(n: usize) -> Vec<DisplayArea> {
        (0..n)
            .map(|i| {
                let monitor = PxRect::from_size(1920 * i as i32, 0, 1920, 1080);
                DisplayArea {
                    number: i as u32 + 1,
                    monitor,
                    work: monitor,
                    dpi: 96,
                }
            })
            .collect()
    }

    fn local(geom: &PanelGeometry, x: i32, y: i32) -> (usize, usize) {
        let s = panel_surface(geom);
        ((x - s.left) as usize, (y - s.top) as usize)
    }

    fn view(n: usize, target: usize, hot: Option<Hit>) -> PanelView {
        PanelView {
            numbers: (1..=n as u32).collect(),
            target,
            hot,
        }
    }

    #[test]
    fn surface_has_a_margin_around_the_cards() {
        let g =
            panel_geometry(&areas(1), (900, 300), PxRect::from_size(600, 400, 700, 500)).unwrap();
        let s = panel_surface(&g);
        assert_eq!(g.bounds.left - s.left, 57);
        let c = render_panel(&g, &view(1, 0, None), &Theme::LIGHT, &blocks);
        assert_eq!((c.width as i32, c.height as i32), (s.width(), s.height()));
    }

    #[test]
    fn cards_are_opaque_white_and_the_margin_is_soft() {
        let g =
            panel_geometry(&areas(2), (900, 300), PxRect::from_size(600, 400, 700, 500)).unwrap();
        let c = render_panel(&g, &view(2, 0, None), &Theme::LIGHT, &blocks);
        let lc = g.layout_card;
        // A point of the layout card between two boxes is the card colour.
        let (x, y) = local(&g, g.boxes[0].right + 3, lc.top + 4);
        assert_eq!(c.get(x, y), Some((255, 255, 255, 255)));
        // The outermost margin pixel has no ink.
        assert_eq!(c.get(0, 0).unwrap().3, 0);
        // Below the card the shadow darkens.
        let (sx, sy) = local(&g, (lc.left + lc.right) / 2, lc.bottom + 6);
        assert!(c.get(sx, sy).unwrap().3 > 10);
    }

    #[test]
    fn the_hot_region_is_filled_with_the_accent_and_others_are_not() {
        let g =
            panel_geometry(&areas(1), (900, 300), PxRect::from_size(600, 400, 700, 500)).unwrap();
        let hot = Some(Hit::Region(Region::Right));
        let c = render_panel(&g, &view(1, 0, hot), &Theme::LIGHT, &blocks);
        let cell = g.region_cell(Region::Right);
        let (x, y) = local(
            &g,
            (cell.left + cell.right) / 2 + 3,
            (cell.top + cell.bottom) / 2,
        );
        let p = c.get(x, y).unwrap();
        assert!(p.1 > 100 && p.0 < 60, "accent expected, got {p:?}");
        let other = g.region_cell(Region::Left);
        let (x, y) = local(
            &g,
            (other.left + other.right) / 2 - 3,
            (other.top + other.bottom) / 2,
        );
        let q = c.get(x, y).unwrap();
        assert!(q.0 > 200, "idle box expected, got {q:?}");
        // Without a hot region nothing is filled.
        let c = render_panel(&g, &view(1, 0, None), &Theme::LIGHT, &blocks);
        let q = c.get(x, y).unwrap();
        assert!(q.0 > 200);
    }

    #[test]
    fn the_hot_region_is_the_full_accent_like_the_approved_look() {
        let g =
            panel_geometry(&areas(1), (900, 300), PxRect::from_size(600, 400, 700, 500)).unwrap();
        for (theme, accent) in [
            (Theme::LIGHT, (0x0a, 0x7f, 0x70)),
            (Theme::DARK, (0x2d, 0xd4, 0xbf)),
        ] {
            let hot = Some(Hit::Region(Region::Left));
            let c = render_panel(&g, &view(1, 0, hot), &theme, &blocks);
            let cell = g.region_cell(Region::Left);
            let (x, y) = local(
                &g,
                (cell.left + cell.right) / 2 - 4,
                (cell.top + cell.bottom) / 2 + 6,
            );
            assert_eq!(c.get(x, y), Some((accent.0, accent.1, accent.2, 255)));
        }
    }

    #[test]
    fn box_rules_are_crisp_at_every_scale() {
        for dpi in [96u32, 120, 144, 168, 192] {
            let mut a = areas(1);
            a[0].dpi = dpi;
            let g = panel_geometry(&a, (900, 300), PxRect::from_size(600, 400, 700, 500)).unwrap();
            let c = render_panel(&g, &view(1, 0, None), &Theme::LIGHT, &blocks);
            let line = (0xb9, 0xc0, 0xcc, 255);
            let fill = (0xee, 0xf0, 0xf4, 255);
            let want = (1.5 * dpi as f32 / 96.0).round().max(1.0) as usize;
            // A row across the vertical rule of the left and right box, a
            // quarter down, away from the horizontal rule.
            let b = g.boxes[1];
            let y = b.top + b.height() / 4;
            let mut ink = 0;
            for x in (b.left + 6)..(b.right - 6) {
                let (lx, ly) = local(&g, x, y);
                let p = c.get(lx, ly).unwrap();
                assert!(p == line || p == fill, "dpi {dpi} x {x}: soft pixel {p:?}");
                if p == line {
                    ink += 1;
                }
            }
            assert_eq!(ink, want, "dpi {dpi}: vertical rule width");
            // A column across the horizontal rule of the top and bottom box.
            let b = g.boxes[2];
            let x = b.left + b.width() / 3;
            let mut ink = 0;
            for y in (b.top + 6)..(b.bottom - 6) {
                let (lx, ly) = local(&g, x, y);
                let p = c.get(lx, ly).unwrap();
                assert!(p == line || p == fill, "dpi {dpi} y {y}: soft pixel {p:?}");
                if p == line {
                    ink += 1;
                }
            }
            assert_eq!(ink, want, "dpi {dpi}: horizontal rule width");
        }
    }

    #[test]
    fn rule_span_is_on_whole_pixels_and_centred() {
        assert_eq!(rule_span(0.0, 90.0, 1.5), (44.0, 46.0));
        assert_eq!(rule_span(0.0, 113.0, 1.875), (56.0, 58.0));
        assert_eq!(rule_span(0.0, 158.0, 2.625), (78.0, 81.0));
        assert_eq!(rule_span(10.0, 20.0, 0.4), (15.0, 16.0));
    }

    #[test]
    fn the_target_button_is_accent_and_the_other_is_soft() {
        let g =
            panel_geometry(&areas(2), (900, 300), PxRect::from_size(600, 400, 700, 500)).unwrap();
        let c = render_panel(
            &g,
            &view(2, 1, Some(Hit::Display(1))),
            &Theme::LIGHT,
            &blocks,
        );
        let b0 = g.buttons[0].1;
        let b1 = g.buttons[1].1;
        let (x0, y0) = local(&g, b0.left + 6, b0.top + 6);
        let (x1, y1) = local(&g, b1.left + 6, b1.top + 6);
        let p0 = c.get(x0, y0).unwrap();
        let p1 = c.get(x1, y1).unwrap();
        assert!(p0.0 > 200, "idle button is light: {p0:?}");
        assert!(p1.0 < 60 && p1.1 > 100, "target button is accent: {p1:?}");
    }

    #[test]
    fn dark_look_uses_the_bright_accent_and_dark_cards() {
        let g =
            panel_geometry(&areas(2), (900, 300), PxRect::from_size(600, 400, 700, 500)).unwrap();
        let c = render_panel(&g, &view(2, 0, None), &Theme::DARK, &blocks);
        let lc = g.layout_card;
        let (x, y) = local(&g, g.boxes[0].right + 3, lc.top + 4);
        assert_eq!(c.get(x, y), Some((0x1b, 0x1e, 0x23, 255)));
        let b0 = g.buttons[0].1;
        let (x, y) = local(&g, b0.left + 6, b0.top + 6);
        assert_eq!(c.get(x, y), Some((0x2d, 0xd4, 0xbf, 255)));
    }

    #[test]
    fn scaled_panel_grows_with_dpi() {
        let mut a = areas(1);
        a[0].dpi = 144;
        let g = panel_geometry(&a, (900, 300), PxRect::from_size(600, 400, 700, 500)).unwrap();
        let c = render_panel(&g, &view(1, 0, None), &Theme::LIGHT, &blocks);
        assert_eq!(c.width as i32, panel_surface(&g).width());
        assert_eq!(g.layout_card.width(), 445);
    }

    #[test]
    fn badge_is_light_or_lit_and_scales() {
        let plain = render_badge(2, false, 96, &Theme::LIGHT, &blocks);
        let lit = render_badge(2, true, 96, &Theme::LIGHT, &blocks);
        assert_eq!((plain.width, plain.height), (101 + 20, 78 + 20));
        // A corner of the badge body, away from the numeral.
        let p = plain.get(18, 18).unwrap();
        let l = lit.get(18, 18).unwrap();
        assert!(p.0 > 200 && p.3 > 150, "{p:?}");
        assert_eq!((l.0, l.1, l.2, l.3), (0x0a, 0x7f, 0x70, 255));
        let big = render_badge(2, false, 144, &Theme::LIGHT, &blocks);
        assert_eq!((big.width, big.height), (152 + 30, 117 + 30));
        let dark = render_badge(1, false, 96, &Theme::DARK, &blocks);
        assert!(dark.get(18, 18).unwrap().0 < 60);
    }
    #[test]
    fn one_display_panel_has_a_lit_button() {
        let g =
            panel_geometry(&areas(1), (900, 300), PxRect::from_size(600, 400, 700, 500)).unwrap();
        let c = render_panel(&g, &view(1, 0, None), &Theme::LIGHT, &blocks);
        let b = g.buttons[0].1;
        let (x, y) = local(&g, b.left + 8, b.top + 8);
        assert_eq!(c.get(x, y), Some((0x0a, 0x7f, 0x70, 255)));
    }

    #[test]
    fn preview_is_a_soft_accent_fill_with_a_border() {
        let c = render_preview(400, 300, 96, &Theme::LIGHT);
        assert_eq!((c.width, c.height), (400, 300));
        let inner = c.get(200, 150).unwrap();
        let near = |a: u8, b: u8| (a as i32 - b as i32).abs() <= 3;
        assert!(
            near(inner.0, 0x0a) && near(inner.1, 0x7f) && near(inner.2, 0x70),
            "{inner:?}"
        );
        assert!(
            (40..=52).contains(&inner.3),
            "about 18 percent: {}",
            inner.3
        );
        assert_eq!(c.get(200, 0).unwrap().3, 255);
        assert_eq!(c.get(0, 0).unwrap().3, 0);
        let dark = render_preview(400, 300, 144, &Theme::DARK);
        assert_eq!(
            dark.get(200, 2).unwrap().3,
            255,
            "3 px border at 150 percent"
        );
        let p = dark.get(200, 150).unwrap();
        assert!(
            near(p.0, 0x2d) && near(p.1, 0xd4) && near(p.2, 0xbf),
            "{p:?}"
        );
    }
}

#[cfg(test)]
mod token_tests {
    use super::*;

    /// The colour table before it moved to the tokens; the token values must
    /// give the same pixels.
    #[test]
    fn token_colours_equal_the_approved_table() {
        let light = Theme {
            surface: Color::rgb(0xff, 0xff, 0xff),
            soft: Color::rgb(0xf5, 0xf6, 0xf8),
            text: Color::rgb(0x14, 0x16, 0x1a),
            line: Color::rgb(0xe4, 0xe7, 0xec),
            accent: Color::rgb(0x0a, 0x7f, 0x70),
            accent_soft: Color::rgba(0x0a, 0x7f, 0x70, 41),
            on_accent: Color::rgb(0xff, 0xff, 0xff),
            box_fill: Color::rgb(0xee, 0xf0, 0xf4),
            box_line: Color::rgb(0xb9, 0xc0, 0xcc),
            shadow: Color::rgba(0x14, 0x16, 0x1a, 46),
            shadow_near: Color::rgba(0x14, 0x16, 0x1a, 20),
            badge: Color::rgba(0xff, 0xff, 0xff, 209),
            badge_text: Color::rgb(0x14, 0x16, 0x1a),
        };
        let dark = Theme {
            surface: Color::rgb(0x1b, 0x1e, 0x23),
            soft: Color::rgb(0x16, 0x18, 0x1c),
            text: Color::rgb(0xf3, 0xf4, 0xf6),
            line: Color::rgb(0x2a, 0x2e, 0x35),
            accent: Color::rgb(0x2d, 0xd4, 0xbf),
            accent_soft: Color::rgba(0x2d, 0xd4, 0xbf, 61),
            on_accent: Color::rgb(0x0e, 0x10, 0x13),
            box_fill: Color::rgb(0x26, 0x2a, 0x31),
            box_line: Color::rgb(0x4a, 0x50, 0x5b),
            shadow: Color::rgba(0, 0, 0, 120),
            shadow_near: Color::rgba(0, 0, 0, 70),
            badge: Color::rgba(0x14, 0x16, 0x1b, 209),
            badge_text: Color::rgb(0xf3, 0xf4, 0xf6),
        };
        assert_eq!(Theme::LIGHT, light);
        assert_eq!(Theme::DARK, dark);
    }

    #[test]
    fn the_drag_panel_keeps_the_brand_teal_with_a_system_accent() {
        let t = crate::theme::Theme {
            palette: tokens::LIGHT_SYSTEM_SAMPLE,
            system_accent: true,
            ..crate::theme::Theme::LIGHT
        };
        assert_eq!(Theme::for_theme(&t), Theme::LIGHT);
    }

    #[test]
    fn high_contrast_uses_system_colours_and_no_shadow() {
        let t = crate::theme::Theme {
            scheme: crate::theme::Scheme::Contrast,
            palette: tokens::contrast_palette(&tokens::CONTRAST_DARK_SAMPLE),
            ..crate::theme::Theme::DARK
        };
        let p = Theme::for_theme(&t);
        assert_eq!(p.surface, tokens::CONTRAST_DARK_SAMPLE.window);
        assert_eq!(p.accent, tokens::CONTRAST_DARK_SAMPLE.highlight);
        assert_eq!(p.shadow.a, 0);
    }

    #[test]
    fn the_drag_panel_follows_the_theme_setting() {
        use crate::theme::{AppMode, FixedValues};
        for system_light in [true, false] {
            let system = FixedValues {
                light_mode: Some(system_light),
                ..FixedValues::default()
            };
            assert_eq!(Theme::for_setting(AppMode::Light, &system), Theme::LIGHT);
            assert_eq!(Theme::for_setting(AppMode::Dark, &system), Theme::DARK);
            assert_eq!(
                Theme::for_setting(AppMode::System, &system),
                Theme::for_mode(system_light),
                "System follows the Windows app mode"
            );
        }
    }
}
