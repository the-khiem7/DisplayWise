//! The resolved look of every window: colours for the app mode, the accent
//! source and high contrast, plus the reduced motion switch.
//!
//! The system values come through [`SystemValues`], so tests inject them. The
//! Windows implementation only reads values; it never writes a setting.

use crate::contrast;
use crate::raster::Color;
use crate::tokens::{self, AccentSet, AccentShades, Elevation, Palette, ShadowLayer, SystemColors};

/// The app mode setting (`appearance.theme`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AppMode {
    /// Follow the Windows app mode.
    #[default]
    System,
    Light,
    Dark,
}

/// Where the accent comes from (`appearance.accent`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AccentSource {
    /// The Windows accent colour, the brand teal when it cannot be used.
    #[default]
    System,
    /// Always the brand teal.
    Brand,
}

/// The user's appearance settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Preferences {
    pub mode: AppMode,
    pub accent: AccentSource,
}

/// Read-only system values the theme depends on. `None` means the value could
/// not be read; the theme then uses its default for it.
pub trait SystemValues {
    /// True when Windows apps use the light mode.
    fn light_mode(&self) -> Option<bool>;
    /// The accent colour and its shades.
    fn accent_shades(&self) -> Option<AccentShades>;
    /// The system colours when high contrast is on, `None` when it is off.
    fn high_contrast(&self) -> Option<SystemColors>;
    /// True when the Windows animation effects are on.
    fn animations(&self) -> Option<bool>;
}

/// Fixed system values, for tests and for places without a system.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FixedValues {
    pub light_mode: Option<bool>,
    pub accent: Option<AccentShades>,
    pub high_contrast: Option<SystemColors>,
    pub animations: Option<bool>,
}

impl SystemValues for FixedValues {
    fn light_mode(&self) -> Option<bool> {
        self.light_mode
    }
    fn accent_shades(&self) -> Option<AccentShades> {
        self.accent
    }
    fn high_contrast(&self) -> Option<SystemColors> {
        self.high_contrast
    }
    fn animations(&self) -> Option<bool> {
        self.animations
    }
}

/// Which colour scheme is in use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scheme {
    Light,
    Dark,
    /// Windows high contrast: every token maps to a system colour.
    Contrast,
}

/// The look every window draws with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    pub scheme: Scheme,
    /// Colours of the scheme with the accent applied.
    pub palette: Palette,
    /// True when the accent came from the system (false: brand teal).
    pub system_accent: bool,
    /// True when the app should not animate (durations and offsets are zero).
    pub reduced_motion: bool,
    /// True when the scheme is dark or a dark contrast theme, for the title bar
    /// and the UI library's dark mode.
    pub dark: bool,
}

impl Theme {
    /// Light theme with the brand accent and motion on.
    pub const LIGHT: Theme = Theme {
        scheme: Scheme::Light,
        palette: tokens::LIGHT,
        system_accent: false,
        reduced_motion: false,
        dark: false,
    };

    /// Dark theme with the brand accent and motion on.
    pub const DARK: Theme = Theme {
        scheme: Scheme::Dark,
        palette: tokens::DARK,
        system_accent: false,
        reduced_motion: false,
        dark: true,
    };

    /// Resolves the theme from the settings and the system values.
    pub fn resolve(prefs: Preferences, system: &dyn SystemValues) -> Theme {
        let reduced_motion = system.animations() == Some(false);
        if let Some(sys) = system.high_contrast() {
            return Theme {
                scheme: Scheme::Contrast,
                palette: tokens::contrast_palette(&sys),
                system_accent: false,
                reduced_motion,
                dark: contrast::luminance(sys.window) < 0.5,
            };
        }
        let light = match prefs.mode {
            AppMode::Light => true,
            AppMode::Dark => false,
            AppMode::System => system.light_mode().unwrap_or(true),
        };
        let base = if light { tokens::LIGHT } else { tokens::DARK };
        let system_set = match prefs.accent {
            AccentSource::Brand => None,
            AccentSource::System => system
                .accent_shades()
                .and_then(|s| system_accent(&base, &s, light)),
        };
        Theme {
            scheme: if light { Scheme::Light } else { Scheme::Dark },
            palette: system_set.map_or(base, |a| base.with_accent(&a)),
            system_accent: system_set.is_some(),
            reduced_motion,
            dark: !light,
        }
    }

    /// The shadow layers of an elevation in this theme (none in high contrast).
    pub fn shadows(&self, level: &Elevation) -> &'static [ShadowLayer] {
        match self.scheme {
            Scheme::Light => level.light,
            Scheme::Dark => level.dark,
            Scheme::Contrast => &[],
        }
    }

    /// A motion duration in seconds, zero with reduced motion.
    pub fn duration(&self, ms: u32) -> f32 {
        if self.reduced_motion {
            0.0
        } else {
            ms as f32 / 1000.0
        }
    }

    /// A motion distance or scale offset in points, zero with reduced motion.
    pub fn offset(&self, points: f32) -> f32 {
        if self.reduced_motion {
            0.0
        } else {
            points
        }
    }

    /// The brand accent of this scheme, which the drag panel keeps whatever
    /// the accent setting is.
    pub fn brand(&self) -> AccentSet {
        match self.scheme {
            Scheme::Light => tokens::BRAND_LIGHT,
            Scheme::Dark => tokens::BRAND_DARK,
            Scheme::Contrast => self.palette.accent(),
        }
    }
}

/// The accent tokens built from system shades with the design system rule,
/// moving to the next darker (light theme) or lighter (dark theme) shade while
/// a checked pair fails; `None` when no shade passes (use the brand teal).
pub fn system_accent(base: &Palette, s: &AccentShades, light: bool) -> Option<AccentSet> {
    // (default, hover, pressed) per try, from the shades of the rule outwards.
    let tries: Vec<(Color, Color, Color)> = if light {
        vec![
            (s.dark1, s.dark2, s.accent),
            (s.dark2, s.dark3, s.dark1),
            (s.dark3, s.dark3, s.dark2),
        ]
    } else {
        let pressed = Color::rgba(s.light3.r, s.light3.g, s.light3.b, 0xcc);
        vec![(s.light2, s.light1, pressed), (s.light3, s.light2, pressed)]
    };
    let white = Color::rgb(0xff, 0xff, 0xff);
    for (default, hover, pressed) in tries {
        let set = if light {
            AccentSet {
                default,
                hover,
                pressed,
                soft: Color::rgba(default.r, default.g, default.b, 0x29),
                text: hover,
                disabled: base.accent_disabled,
                on_accent: on_accent(default, white, base.text_primary),
            }
        } else {
            AccentSet {
                default,
                hover,
                pressed,
                soft: Color::rgba(default.r, default.g, default.b, 0x3d),
                text: default,
                disabled: base.accent_disabled,
                on_accent: on_accent(default, Color::rgb(0x0e, 0x10, 0x13), white),
            }
        };
        if contrast::failing(&base.with_accent(&set)).is_empty() {
            return Some(set);
        }
    }
    None
}

/// The text colour with the higher contrast against the accent fill; the
/// first one wins a tie.
fn on_accent(fill: Color, first: Color, second: Color) -> Color {
    if contrast::ratio(first, fill) >= contrast::ratio(second, fill) {
        first
    } else {
        second
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::{CONTRAST_DARK_SAMPLE, CONTRAST_LIGHT_SAMPLE, SYSTEM_SAMPLE_SHADES};

    fn values(light: bool) -> FixedValues {
        FixedValues {
            light_mode: Some(light),
            accent: Some(SYSTEM_SAMPLE_SHADES),
            high_contrast: None,
            animations: Some(true),
        }
    }

    #[test]
    fn the_system_sample_accent_gives_the_token_values() {
        let light = Theme::resolve(Preferences::default(), &values(true));
        assert_eq!(light.scheme, Scheme::Light);
        assert!(light.system_accent);
        assert_eq!(light.palette, tokens::LIGHT_SYSTEM_SAMPLE);
        let dark = Theme::resolve(Preferences::default(), &values(false));
        assert!(dark.dark);
        assert_eq!(dark.palette, tokens::DARK_SYSTEM_SAMPLE);
    }

    #[test]
    fn brand_setting_and_unreadable_accent_give_the_brand_teal() {
        let prefs = Preferences {
            mode: AppMode::System,
            accent: AccentSource::Brand,
        };
        assert_eq!(Theme::resolve(prefs, &values(true)), Theme::LIGHT);
        let mut v = values(false);
        v.accent = None;
        assert_eq!(Theme::resolve(Preferences::default(), &v), Theme::DARK);
    }

    #[test]
    fn the_app_mode_setting_wins_over_the_system_and_light_is_the_default() {
        let prefs = Preferences {
            mode: AppMode::Dark,
            accent: AccentSource::Brand,
        };
        assert_eq!(Theme::resolve(prefs, &values(true)).scheme, Scheme::Dark);
        let unknown = FixedValues::default();
        let t = Theme::resolve(Preferences::default(), &unknown);
        assert_eq!(t, Theme::LIGHT);
        assert!(!t.reduced_motion, "unknown animation setting keeps motion");
    }

    #[test]
    fn a_too_light_accent_moves_to_a_darker_shade_or_falls_back() {
        // A pale yellow accent: dark1 fails on white, dark3 passes.
        let pale = AccentShades {
            accent: Color::rgb(0xff, 0xe0, 0x66),
            light1: Color::rgb(0xff, 0xea, 0x8c),
            light2: Color::rgb(0xff, 0xf2, 0xb0),
            light3: Color::rgb(0xff, 0xf8, 0xd6),
            dark1: Color::rgb(0xc8, 0xa8, 0x00),
            dark2: Color::rgb(0x8a, 0x70, 0x00),
            dark3: Color::rgb(0x5c, 0x4a, 0x00),
        };
        let set = system_accent(&tokens::LIGHT, &pale, true).expect("a darker shade passes");
        assert_ne!(set.default, pale.dark1);
        assert!(contrast::failing(&tokens::LIGHT.with_accent(&set)).is_empty());
        // All shades white: nothing passes in the light theme.
        let white = Color::rgb(0xff, 0xff, 0xff);
        let none = AccentShades {
            accent: white,
            light1: white,
            light2: white,
            light3: white,
            dark1: white,
            dark2: white,
            dark3: white,
        };
        let mut v = values(true);
        v.accent = Some(none);
        let t = Theme::resolve(Preferences::default(), &v);
        assert!(!t.system_accent);
        assert_eq!(t.palette, tokens::LIGHT);
    }

    #[test]
    fn high_contrast_maps_to_system_colours_and_drops_shadows() {
        let mut v = values(true);
        v.high_contrast = Some(CONTRAST_DARK_SAMPLE);
        let t = Theme::resolve(Preferences::default(), &v);
        assert_eq!(t.scheme, Scheme::Contrast);
        assert!(t.dark);
        assert_eq!(t.palette.surface_card, CONTRAST_DARK_SAMPLE.window);
        assert_eq!(t.palette.accent_default, CONTRAST_DARK_SAMPLE.highlight);
        assert!(t.shadows(&tokens::elevation::LEVEL_3).is_empty());
        v.high_contrast = Some(CONTRAST_LIGHT_SAMPLE);
        assert!(!Theme::resolve(Preferences::default(), &v).dark);
    }

    #[test]
    fn reduced_motion_zeroes_durations_and_offsets() {
        let mut v = values(true);
        v.animations = Some(false);
        let t = Theme::resolve(Preferences::default(), &v);
        assert!(t.reduced_motion);
        assert_eq!(t.duration(tokens::motion::NORMAL_MS), 0.0);
        assert_eq!(t.offset(tokens::motion::ENTER_OFFSET), 0.0);
        let on = Theme::LIGHT;
        assert!((on.duration(tokens::motion::NORMAL_MS) - 0.16).abs() < 1e-6);
        assert_eq!(on.shadows(&tokens::elevation::LEVEL_3).len(), 2);
    }
}
