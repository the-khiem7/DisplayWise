//! WCAG 2.2 contrast of colour pairs, the same arithmetic as
//! `docs/design/tools/check_contrast.py`. Pure.

use crate::raster::Color;
use crate::tokens::{ContrastPair, PairKind, Palette, EXEMPT, PAIRS};

/// Needed ratio for a pair kind (WCAG 1.4.3 and 1.4.11).
pub fn needed(kind: PairKind) -> f32 {
    match kind {
        PairKind::Text => 4.5,
        PairKind::Ui => 3.0,
    }
}

/// A colour with alpha composited over an opaque colour, rounded per channel.
pub fn over(top: Color, bottom: Color) -> Color {
    let a = top.a as f32 / 255.0;
    let mix = |t: u8, b: u8| (t as f32 * a + b as f32 * (1.0 - a)).round() as u8;
    Color::rgb(
        mix(top.r, bottom.r),
        mix(top.g, bottom.g),
        mix(top.b, bottom.b),
    )
}

/// Relative luminance of the colour (alpha ignored).
pub fn luminance(c: Color) -> f32 {
    let channel = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(c.r) + 0.7152 * channel(c.g) + 0.0722 * channel(c.b)
}

/// Contrast ratio of two opaque colours, 1 to 21.
pub fn ratio(a: Color, b: Color) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// Ratio of a pair in a palette; `None` when a name is unknown or the bottom
/// layer of the background is not opaque.
pub fn pair_ratio(palette: &Palette, pair: &ContrastPair) -> Option<f32> {
    let (last, rest) = pair.bg.split_last()?;
    let mut bg = palette.get(last)?;
    if bg.a != 255 {
        return None;
    }
    for name in rest.iter().rev() {
        bg = over(palette.get(name)?, bg);
    }
    let mut fg = palette.get(pair.fg)?;
    if fg.a != 255 {
        fg = over(fg, bg);
    }
    Some(ratio(fg, bg))
}

/// The checked pairs that fail in a palette, with their ratio (0 when the
/// pair cannot be computed). Exempt foregrounds are skipped.
pub fn failing(palette: &Palette) -> Vec<(&'static ContrastPair, f32)> {
    PAIRS
        .iter()
        .filter(|p| !EXEMPT.contains(&p.fg))
        .filter_map(|p| match pair_ratio(palette, p) {
            Some(r) if r >= needed(p.kind) => None,
            Some(r) => Some((p, r)),
            None => Some((p, 0.0)),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::{self, contrast_palette};

    #[test]
    fn every_pair_passes_in_every_token_theme() {
        let themes = [
            ("light/brand", tokens::LIGHT),
            ("dark/brand", tokens::DARK),
            ("light/system-sample", tokens::LIGHT_SYSTEM_SAMPLE),
            ("dark/system-sample", tokens::DARK_SYSTEM_SAMPLE),
            (
                "contrast-dark",
                contrast_palette(&tokens::CONTRAST_DARK_SAMPLE),
            ),
            (
                "contrast-light",
                contrast_palette(&tokens::CONTRAST_LIGHT_SAMPLE),
            ),
        ];
        let mut checked = 0;
        for (label, palette) in themes {
            let bad = failing(&palette);
            assert!(bad.is_empty(), "{label}: {bad:?}");
            checked += PAIRS.len();
        }
        // The same count the design tool reports (58 pairs in six themes).
        assert_eq!(checked, 348);
    }

    #[test]
    fn ratio_matches_known_values() {
        let white = Color::rgb(255, 255, 255);
        let black = Color::rgb(0, 0, 0);
        assert!((ratio(white, black) - 21.0).abs() < 0.01);
        assert!((ratio(white, white) - 1.0).abs() < 1e-6);
        // Lowest text ratio of the design tool: white on the pressed sample accent.
        let pressed = tokens::LIGHT_SYSTEM_SAMPLE.accent_pressed;
        assert!((ratio(white, pressed) - 4.53).abs() < 0.01);
    }

    #[test]
    fn alpha_is_composited_over_the_layer_below() {
        let half = Color::rgba(0, 0, 0, 128);
        assert_eq!(
            over(half, Color::rgb(255, 255, 255)),
            Color::rgb(127, 127, 127)
        );
    }
}
