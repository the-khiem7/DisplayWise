//! Drawing of the toast stack onto one [`Canvas`] with per-pixel alpha: each
//! card with the `elevation.3` shadow, `radius.xl` corners on
//! `color.surface.card`, the mark, the icon in the colour of its tone, the
//! title, the line, the action button and the close button, each card with
//! its own opacity and slide offset.
//!
//! Pure: text and icons come from functions the caller passes in.

use crate::geometry::{logical_to_physical, PxRect};
use crate::panel_draw::{mix, subtle_fill, Align, IconFn, Painter, TextFn};
use crate::panel_render::shadow_margin;
use crate::raster::{Canvas, Color};
use crate::theme::Theme;
use crate::toast::{CardLayout, Part, ToastSpec, Tone};
use crate::tokens::{elevation, radius, size, typography, Palette};

/// One card to draw: what it says, its layout, where it sits on screen and
/// how it looks this frame.
#[derive(Debug, Clone, PartialEq)]
pub struct CardDraw {
    pub spec: ToastSpec,
    pub layout: CardLayout,
    /// The card rectangle on screen, without the slide offset.
    pub rect: PxRect,
    pub opacity: f32,
    /// Downward slide offset in points.
    pub offset: f32,
    pub hover: Option<Part>,
    pub pressed: Option<Part>,
}

/// The icon colour of a tone.
pub fn tone_color(p: &Palette, tone: Tone) -> Color {
    match tone {
        Tone::Accent => p.accent_text,
        Tone::Neutral => p.text_secondary,
        Tone::Success => p.status_success,
        Tone::Warning => p.status_warning,
        Tone::Error => p.status_error,
    }
}

/// The screen rectangle the canvas of a stack covers: every card plus the
/// shadow margin. `None` with no card.
pub fn stack_surface(cards: &[CardDraw], dpi: u32) -> Option<PxRect> {
    let m = shadow_margin(dpi);
    let slide = logical_to_physical(crate::tokens::motion::ENTER_OFFSET, dpi);
    cards
        .iter()
        .map(|c| c.rect)
        .reduce(|a, b| PxRect {
            left: a.left.min(b.left),
            top: a.top.min(b.top),
            right: a.right.max(b.right),
            bottom: a.bottom.max(b.bottom),
        })
        .map(|u| PxRect {
            left: u.left - m,
            top: u.top - m,
            right: u.right + m,
            bottom: u.bottom + m + slide,
        })
}

/// Draws one card on a canvas of the card size plus the shadow margin.
pub fn render_card(card: &CardDraw, theme: &Theme, dpi: u32, text: TextFn, icon: IconFn) -> Canvas {
    let m = shadow_margin(dpi);
    let l = &card.layout;
    let mut d = Painter {
        canvas: Canvas::new((l.width + 2 * m) as usize, (l.height + 2 * m) as usize),
        m,
        dpi,
        text,
        icon,
    };
    let p = theme.palette;
    let body = d.r(PxRect {
        left: 0,
        top: 0,
        right: l.width,
        bottom: l.height,
    });
    let r_xl = d.pf(radius::XL);
    let stroke = d.pf(size::STROKE).max(1.0).round();
    for layer in theme.shadows(&elevation::LEVEL_3).iter().rev() {
        d.canvas
            .shadow_rrect(body, r_xl, d.pf(layer.y), d.pf(layer.blur), layer.color);
    }
    d.canvas.fill_rrect(body, r_xl, p.surface_card);

    d.mark(l.mark, &p);
    d.icon(
        card.spec.icon,
        size::ICON_SM,
        l.icon.left,
        l.icon.top,
        tone_color(&p, card.spec.tone),
    );
    let title_style = typography::BODY_STRONG;
    d.line(
        &card.spec.title,
        title_style,
        l.title.left,
        l.title.top,
        l.title.width(),
        p.text_primary,
        Align::Left,
    );
    d.line(
        &card.spec.line,
        typography::CAPTION,
        l.line.left,
        l.line.top,
        l.line.width(),
        p.text_secondary,
        Align::Left,
    );

    if let (Some(a), Some((label, _))) = (l.action, card.spec.action.as_ref()) {
        let (hover, press) = state(card, Part::Action);
        let r = d.r(a);
        let fill = mix(
            mix(p.control_fill, p.control_fill_hover, hover),
            p.control_fill_pressed,
            press,
        );
        d.canvas.fill_rrect(r, d.pf(radius::SM), fill);
        d.canvas
            .stroke_rrect(r, d.pf(radius::SM), stroke, p.stroke_control);
        let (_, line) = d.style_px(typography::BODY);
        let fg = mix(p.control_text, p.text_secondary, press);
        d.line(
            label,
            typography::BODY,
            (a.left + a.right) / 2,
            a.top + (a.height() - line) / 2,
            a.width() - 2 * d.p(crate::tokens::space::SM),
            fg,
            Align::Center,
        );
    }

    let (hover, press) = state(card, Part::Close);
    let r = d.r(l.close);
    d.canvas
        .fill_rrect(r, d.pf(radius::SM), subtle_fill(&p, hover, press));
    let s = d.p(size::ICON_SM);
    d.icon(
        "close",
        size::ICON_SM,
        (l.close.left + l.close.right - s) / 2,
        (l.close.top + l.close.bottom - s) / 2,
        p.text_secondary,
    );
    d.canvas.stroke_rrect(body, r_xl, stroke, p.stroke_card);
    d.canvas
}

fn state(card: &CardDraw, part: Part) -> (f32, f32) {
    let hover = if card.hover == Some(part) { 1.0 } else { 0.0 };
    let press = if card.pressed == Some(part) && card.hover == Some(part) {
        1.0
    } else {
        0.0
    };
    (hover, press)
}

/// Draws the stack on one canvas covering [`stack_surface`]; returns the
/// canvas and that rectangle.
pub fn render_stack(
    cards: &[CardDraw],
    theme: &Theme,
    dpi: u32,
    text: TextFn,
    icon: IconFn,
) -> Option<(Canvas, PxRect)> {
    let surface = stack_surface(cards, dpi)?;
    let m = shadow_margin(dpi);
    let mut canvas = Canvas::new(surface.width() as usize, surface.height() as usize);
    for card in cards {
        let c = render_card(card, theme, dpi, text, icon);
        let dy = logical_to_physical(card.offset, dpi);
        canvas.draw_canvas(
            &c,
            card.rect.left - m - surface.left,
            card.rect.top - m - surface.top + dy,
            card.opacity,
        );
    }
    // the faint end of the shadow lets clicks through to the desktop
    for px in &mut canvas.pixels {
        if (*px >> 24) < 6 {
            *px = 0;
        }
    }
    Some((canvas, surface))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panel_draw::tests::{blocks, squares};
    use crate::toast::{card_layout, stack_rects, ToastAction};

    fn cards(dpi: u32) -> Vec<CardDraw> {
        let specs = [
            ToastSpec::new(
                Tone::Accent,
                "cursor-lock-filled",
                "Cursor locked to display 1",
                "Press Ctrl+Alt+L to release it.",
            ),
            ToastSpec::new(
                Tone::Warning,
                "warning-filled",
                "Code: 2 of 3 placed",
                "terminal.exe timed out.",
            )
            .with_action("Show details", ToastAction::ShowGroupResult(1)),
        ];
        let layouts: Vec<CardLayout> = specs.iter().map(|s| card_layout(s, dpi, 60)).collect();
        let work = PxRect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        };
        let rects = stack_rects(
            &layouts.iter().map(|l| l.height).collect::<Vec<_>>(),
            work,
            dpi,
            None,
        );
        specs
            .into_iter()
            .zip(layouts)
            .zip(rects)
            .map(|((spec, layout), rect)| CardDraw {
                spec,
                layout,
                rect,
                opacity: 1.0,
                offset: 0.0,
                hover: None,
                pressed: None,
            })
            .collect()
    }

    fn at(c: &Canvas, surface: PxRect, x: i32, y: i32) -> (u8, u8, u8, u8) {
        c.get((x - surface.left) as usize, (y - surface.top) as usize)
            .unwrap()
    }

    #[test]
    fn the_stack_canvas_covers_the_cards_and_their_shadow() {
        for theme in [Theme::LIGHT, Theme::DARK] {
            let cs = cards(96);
            let (c, s) = render_stack(&cs, &theme, 96, &blocks, &squares).unwrap();
            assert_eq!((c.width as i32, c.height as i32), (s.width(), s.height()));
            let card = cs[1].rect;
            // the card face is opaque surface colour away from its content
            let face = at(&c, s, card.right - 30, card.bottom - 6);
            let sc = theme.palette.surface_card;
            assert_eq!((face.0, face.1, face.2, face.3), (sc.r, sc.g, sc.b, 255));
            // the shadow is under the card and fades out
            assert!(at(&c, s, card.left + 40, card.bottom + 8).3 > 0);
            assert_eq!(at(&c, s, s.left, s.top).3, 0);
            // the mark is brand teal
            let mk = cs[1].layout.mark;
            let b = theme.palette.brand_default;
            let m = at(
                &c,
                s,
                card.left + mk.left + 2,
                card.top + mk.top + mk.height() / 2,
            );
            assert_eq!((m.0, m.1, m.2), (b.r, b.g, b.b));
        }
    }

    #[test]
    fn icons_take_the_tone_colour_and_hover_fills_the_buttons() {
        let theme = Theme::LIGHT;
        let mut cs = cards(96);
        let (c, s) = render_stack(&cs, &theme, 96, &blocks, &squares).unwrap();
        let card = cs[1].rect;
        let ic = cs[1].layout.icon;
        let px = at(&c, s, card.left + ic.left + 4, card.top + ic.top + 4);
        let w = theme.palette.status_warning;
        assert_eq!((px.0, px.1, px.2), (w.r, w.g, w.b));
        let cl = cs[1].layout.close;
        let probe = (card.left + cl.left + 1, card.top + cl.top + 1);
        let rest = at(&c, s, probe.0, probe.1);
        cs[1].hover = Some(Part::Close);
        let (c2, s2) = render_stack(&cs, &theme, 96, &blocks, &squares).unwrap();
        assert_ne!(at(&c2, s2, probe.0, probe.1), rest, "hover fill");
        let ac = cs[0].layout.icon;
        let first = cs[0].rect;
        let px = at(&c, s, first.left + ac.left + 4, first.top + ac.top + 4);
        let a = theme.palette.accent_text;
        assert_eq!((px.0, px.1, px.2), (a.r, a.g, a.b));
    }

    #[test]
    fn opacity_and_offset_apply_per_card() {
        let theme = Theme::LIGHT;
        let mut cs = cards(96);
        cs[0].opacity = 0.0;
        cs[1].offset = 8.0;
        let (c, s) = render_stack(&cs, &theme, 96, &blocks, &squares).unwrap();
        let first = cs[0].rect;
        assert_eq!(
            at(&c, s, first.left + 100, first.top + 10).3,
            0,
            "faded out"
        );
        let second = cs[1].rect;
        // the top edge moved down by 8 pixels
        assert!(at(&c, s, second.left + 100, second.top + 2).3 < 255);
        assert_eq!(at(&c, s, second.left + 100, second.top + 10).3, 255);
    }
}
