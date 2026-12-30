//! The egui [`Style`] of a resolved [`Theme`]: colours, spacing, radii,
//! shadows, text styles and motion all come from the design tokens.

use super::c32;
use super::fonts;
use displaywise_platform::theme::Theme;
use displaywise_platform::tokens::{elevation, motion, radius, size, space, typography, TypeStyle};
use displaywise_platform::tokens::{Elevation, ShadowLayer};
use eframe::egui::{
    self, vec2, CornerRadius, FontFamily, FontId, Margin, Shadow, Stroke, Style, TextStyle,
};

/// Text style names besides egui's own (`Small`, `Body`, `Button`, `Heading`).
pub mod text {
    pub const CAPTION: &str = "caption";
    pub const BODY_STRONG: &str = "body-strong";
    pub const BODY_LARGE: &str = "body-large";
    pub const SUBTITLE: &str = "subtitle";
    pub const TITLE: &str = "title";
    pub const KEYCAP: &str = "keycap";
    pub const PANEL_LABEL: &str = "panel-label";
}

/// The egui font of a type token.
pub fn font(style: &TypeStyle) -> FontId {
    let family = if style.size >= typography::TITLE.size {
        FontFamily::Name(fonts::DISPLAY.into())
    } else {
        match style.weight {
            0..=499 => FontFamily::Proportional,
            500..=649 => FontFamily::Name(fonts::STRONG.into()),
            _ => FontFamily::Name(fonts::BOLD.into()),
        }
    };
    FontId::new(style.size, family)
}

/// A whole number of points for egui's integer sizes.
fn r8(v: f32) -> u8 {
    v.round().clamp(0.0, 255.0) as u8
}

fn i8p(v: f32) -> i8 {
    v.round().clamp(-128.0, 127.0) as i8
}

/// egui draws one shadow layer: the largest layer of the elevation.
pub fn shadow(theme: &Theme, level: &Elevation) -> Shadow {
    let layers: &[ShadowLayer] = theme.shadows(level);
    match layers.iter().max_by(|a, b| a.blur.total_cmp(&b.blur)) {
        Some(l) => Shadow {
            offset: [i8p(l.x), i8p(l.y)],
            blur: r8(l.blur),
            spread: 0,
            color: c32(l.color),
        },
        None => Shadow::NONE,
    }
}

/// The corner radius of a radius token.
pub fn corner(points: f32) -> CornerRadius {
    CornerRadius::same(r8(points))
}

/// The full egui style of a theme.
pub fn style(theme: &Theme) -> Style {
    let p = &theme.palette;
    let text_styles = [
        (TextStyle::Small, font(&typography::CAPTION)),
        (TextStyle::Body, font(&typography::BODY)),
        (TextStyle::Button, font(&typography::BODY)),
        (TextStyle::Heading, font(&typography::TITLE)),
        (
            TextStyle::Monospace,
            FontId::monospace(typography::BODY.size - 1.0),
        ),
        (
            TextStyle::Name(text::CAPTION.into()),
            font(&typography::CAPTION),
        ),
        (
            TextStyle::Name(text::BODY_STRONG.into()),
            font(&typography::BODY_STRONG),
        ),
        (
            TextStyle::Name(text::BODY_LARGE.into()),
            font(&typography::BODY_LARGE),
        ),
        (
            TextStyle::Name(text::SUBTITLE.into()),
            font(&typography::SUBTITLE),
        ),
        (
            TextStyle::Name(text::TITLE.into()),
            font(&typography::TITLE),
        ),
        (
            TextStyle::Name(text::KEYCAP.into()),
            font(&typography::KEYCAP),
        ),
        (
            TextStyle::Name(text::PANEL_LABEL.into()),
            font(&typography::PANEL_LABEL),
        ),
    ]
    .into();
    let mut s = Style {
        text_styles,
        ..Style::default()
    };

    let sp = &mut s.spacing;
    sp.item_spacing = vec2(space::SM, space::SM);
    sp.button_padding = vec2(space::MD, (size::CONTROL - typography::BODY.line) / 2.0);
    sp.interact_size = vec2(size::BUTTON_MIN_WIDTH / 2.0, size::CONTROL);
    sp.window_margin = Margin::same(i8p(space::XL));
    sp.menu_margin = Margin::same(i8p(space::XS));
    sp.indent = space::LG;
    sp.icon_width = size::ICON_SM;
    sp.icon_width_inner = size::ICON_SM / 2.0;
    sp.icon_spacing = space::SM;
    sp.tooltip_width = size::TOOLTIP_MAX;
    sp.combo_height = 240.0;

    s.interaction.tooltip_delay = 0.5;
    s.interaction.show_tooltips_only_when_still = false;
    s.animation_time = theme.duration(motion::FAST_MS);

    let v = &mut s.visuals;
    v.dark_mode = theme.dark;
    v.override_text_color = None;
    v.weak_text_color = Some(c32(p.text_secondary));
    v.hyperlink_color = c32(p.text_link);
    v.faint_bg_color = c32(p.surface_soft);
    v.extreme_bg_color = c32(p.control_fill);
    v.text_edit_bg_color = Some(c32(p.control_fill));
    v.warn_fg_color = c32(p.status_warning);
    v.error_fg_color = c32(p.status_error);
    v.panel_fill = c32(p.surface_layer);
    v.window_fill = c32(p.surface_flyout);
    v.window_stroke = Stroke::new(size::STROKE, c32(p.stroke_card));
    v.window_corner_radius = corner(radius::XL);
    v.window_shadow = shadow(theme, &elevation::LEVEL_4);
    v.popup_shadow = shadow(theme, &elevation::LEVEL_2);
    v.menu_corner_radius = corner(radius::MD);
    v.window_highlight_topmost = false;
    v.selection.bg_fill = c32(p.accent_soft);
    v.selection.stroke = Stroke::new(size::STROKE, c32(p.accent_text));
    v.text_cursor.stroke = Stroke::new(2.0, c32(p.accent_default));
    v.slider_trailing_fill = true;
    v.indent_has_left_vline = false;
    v.collapsing_header_frame = true;

    let w = &mut v.widgets;
    let control = corner(radius::MD);
    let border = Stroke::new(size::STROKE, c32(p.stroke_control));
    w.noninteractive.bg_fill = c32(p.surface_card);
    w.noninteractive.weak_bg_fill = c32(p.surface_card);
    w.noninteractive.bg_stroke = Stroke::new(size::STROKE, c32(p.stroke_divider));
    w.noninteractive.fg_stroke = Stroke::new(size::STROKE, c32(p.text_primary));
    w.noninteractive.corner_radius = corner(radius::LG);
    for (state, fill, fg) in [
        (&mut w.inactive, p.control_fill, p.control_text),
        (&mut w.hovered, p.control_fill_hover, p.control_text),
        (&mut w.active, p.control_fill_pressed, p.text_secondary),
        (&mut w.open, p.control_fill_pressed, p.control_text),
    ] {
        state.bg_fill = c32(fill);
        state.weak_bg_fill = c32(fill);
        state.bg_stroke = border;
        state.fg_stroke = Stroke::new(size::STROKE, c32(fg));
        state.corner_radius = control;
        state.expansion = 0.0;
    }
    // The slider and the scroll bar handle use the strong stroke.
    w.inactive.fg_stroke = Stroke::new(size::STROKE, c32(p.control_text));
    s
}

/// Applies the theme to a context: the same style for egui's light and dark
/// slot, so the resolved theme decides and egui does not switch on its own.
pub fn apply(ctx: &egui::Context, theme: &Theme) {
    let st = style(theme);
    ctx.set_style_of(egui::Theme::Light, st.clone());
    ctx.set_style_of(egui::Theme::Dark, st);
    ctx.set_theme(if theme.dark {
        egui::ThemePreference::Dark
    } else {
        egui::ThemePreference::Light
    });
    super::widgets::set_theme(ctx, *theme);
}

/// Every type token in one list, for checks.
pub const TYPE_TOKENS: &[TypeStyle] = &[
    typography::CAPTION,
    typography::BODY,
    typography::BODY_STRONG,
    typography::BODY_LARGE,
    typography::SUBTITLE,
    typography::TITLE,
    typography::PANEL_LABEL,
    typography::KEYCAP,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_and_sizes_come_from_the_tokens() {
        for theme in [Theme::LIGHT, Theme::DARK] {
            let s = style(&theme);
            let p = &theme.palette;
            assert_eq!(s.visuals.panel_fill, c32(p.surface_layer));
            assert_eq!(s.visuals.widgets.inactive.bg_fill, c32(p.control_fill));
            assert_eq!(s.visuals.widgets.hovered.bg_fill, c32(p.control_fill_hover));
            assert_eq!(s.visuals.error_fg_color, c32(p.status_error));
            assert_eq!(s.visuals.dark_mode, theme.dark);
            assert_eq!(s.spacing.interact_size.y, size::CONTROL);
            assert_eq!(s.visuals.window_corner_radius, CornerRadius::same(16));
        }
        // Error text is never the old light red.
        assert_ne!(
            style(&Theme::LIGHT).visuals.error_fg_color,
            egui::Color32::LIGHT_RED
        );
    }

    #[test]
    fn text_styles_use_the_type_tokens_and_weights() {
        let s = style(&Theme::LIGHT);
        let body = &s.text_styles[&TextStyle::Body];
        assert_eq!(body.size, 14.0);
        assert_eq!(body.family, FontFamily::Proportional);
        let strong = &s.text_styles[&TextStyle::Name(text::BODY_STRONG.into())];
        assert_eq!(strong.family, FontFamily::Name(fonts::STRONG.into()));
        let title = &s.text_styles[&TextStyle::Heading];
        assert_eq!(
            (title.size, &title.family),
            (28.0, &FontFamily::Name(fonts::DISPLAY.into()))
        );
        let label = &s.text_styles[&TextStyle::Name(text::PANEL_LABEL.into())];
        assert_eq!(label.family, FontFamily::Name(fonts::BOLD.into()));
    }

    #[test]
    fn shadows_follow_the_theme_and_vanish_in_high_contrast() {
        let light = shadow(&Theme::LIGHT, &elevation::LEVEL_3);
        assert_eq!((light.offset, light.blur), ([0, 13], 34));
        let mut hc = Theme::DARK;
        hc.scheme = displaywise_platform::theme::Scheme::Contrast;
        assert_eq!(shadow(&hc, &elevation::LEVEL_4), Shadow::NONE);
    }

    #[test]
    fn reduced_motion_turns_off_style_animation() {
        let mut t = Theme::LIGHT;
        t.reduced_motion = true;
        assert_eq!(style(&t).animation_time, 0.0);
        assert!((style(&Theme::LIGHT).animation_time - 0.09).abs() < 1e-6);
    }
}
