//! The icon set of `docs/design/icons`, built into the program, and a
//! rasteriser that turns an icon into a coverage mask of any pixel size.
//!
//! The icons draw with `currentColor` only, so a mask tinted with any colour
//! gives every theme and state from one file. Pure: no OS calls.

use crate::raster::Mask;
use resvg::{tiny_skia, usvg};

macro_rules! icon {
    ($name:literal) => {
        (
            $name,
            include_str!(concat!("../../../docs/design/icons/", $name, ".svg")),
        )
    };
}

/// Every icon by file name (without `.svg`), sorted by name.
pub const ICONS: &[(&str, &str)] = &[
    icon!("add"),
    icon!("app-group"),
    icon!("check"),
    icon!("check-filled"),
    icon!("chevron-down"),
    icon!("chevron-right"),
    icon!("clock"),
    icon!("close"),
    icon!("cursor-free"),
    icon!("cursor-lock"),
    icon!("cursor-lock-filled"),
    icon!("cursor-shake"),
    icon!("delete"),
    icon!("display"),
    icon!("edit"),
    icon!("error"),
    icon!("error-filled"),
    icon!("folder"),
    icon!("general"),
    icon!("info"),
    icon!("info-filled"),
    icon!("keyboard"),
    icon!("launch"),
    icon!("layout"),
    icon!("mark"),
    icon!("mic"),
    icon!("mic-filled"),
    icon!("mic-off"),
    icon!("mic-off-filled"),
    icon!("mode-duplicate"),
    icon!("mode-extend"),
    icon!("mode-pc-only"),
    icon!("mode-second-only"),
    icon!("open-external"),
    icon!("record"),
    icon!("record-filled"),
    icon!("screenshot"),
    icon!("settings"),
    icon!("show-desktop"),
    icon!("warning"),
    icon!("warning-filled"),
    icon!("window"),
];

/// The SVG text of an icon.
pub fn svg(name: &str) -> Option<&'static str> {
    ICONS.iter().find(|(n, _)| *n == name).map(|(_, s)| *s)
}

/// The icon drawn at `px` by `px` pixels as a coverage mask (0 is empty,
/// 255 is full ink). `None` for an unknown name, a zero size or an SVG that
/// does not parse.
pub fn rasterize(name: &str, px: u32) -> Option<Mask> {
    let text = svg(name)?.replace("currentColor", "#000");
    let tree = usvg::Tree::from_str(&text, &usvg::Options::default()).ok()?;
    let mut pixmap = tiny_skia::Pixmap::new(px, px)?;
    let size = tree.size();
    let transform =
        tiny_skia::Transform::from_scale(px as f32 / size.width(), px as f32 / size.height());
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    Some(Mask {
        width: px as usize,
        height: px as usize,
        data: pixmap.pixels().iter().map(|p| p.alpha()).collect(),
    })
}

/// A coverage mask tinted with an (r, g, b) colour as premultiplied BGRA
/// bytes, top row first: the pixel layout of a 32-bit top-down DIB that a
/// native menu draws with its alpha.
pub fn tinted_bgra(mask: &Mask, (r, g, b): (u8, u8, u8)) -> Vec<u8> {
    let pre = |c: u8, a: u8| ((c as u32 * a as u32 + 127) / 255) as u8;
    mask.data
        .iter()
        .flat_map(|&a| [pre(b, a), pre(g, a), pre(r, a), a])
        .collect()
}

/// An icon for a native menu item: `px` square, tinted, as [`tinted_bgra`].
pub fn menu_bitmap(name: &str, px: u32, color: (u8, u8, u8)) -> Option<Vec<u8>> {
    rasterize(name, px).map(|m| tinted_bgra(&m, color))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tinted_mask_becomes_premultiplied_bgra_rows() {
        let m = Mask {
            width: 2,
            height: 1,
            data: vec![255, 128],
        };
        let px = tinted_bgra(&m, (200, 100, 50));
        assert_eq!(px, vec![50, 100, 200, 255, 25, 50, 100, 128]);
        assert_eq!(
            menu_bitmap("settings", 20, (0, 0, 0)).unwrap().len(),
            20 * 20 * 4
        );
        assert!(menu_bitmap("nope", 20, (0, 0, 0)).is_none());
    }

    #[test]
    fn the_list_matches_the_icon_folder() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/design/icons");
        let mut files: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter_map(|n| n.strip_suffix(".svg").map(str::to_owned))
            .collect();
        files.sort();
        let listed: Vec<&str> = ICONS.iter().map(|(n, _)| *n).collect();
        assert_eq!(files, listed);
    }

    #[test]
    fn every_icon_draws_some_ink_inside_its_padding() {
        for (name, _) in ICONS {
            let m = rasterize(name, 24).unwrap_or_else(|| panic!("{name} does not draw"));
            let ink: u32 = m.data.iter().map(|&a| a as u32).sum();
            assert!(ink > 255 * 6, "{name} has almost no ink");
            // The one-pixel edge stays empty (about 2 units of padding).
            for i in 0..24 {
                for (x, y) in [(i, 0), (i, 23), (0, i), (23, i)] {
                    assert!(m.data[y * 24 + x] < 64, "{name} ink at the edge {x},{y}");
                }
            }
        }
    }

    #[test]
    fn icons_scale_to_the_token_sizes() {
        for px in [16u32, 20, 24, 30, 48] {
            let m = rasterize("mic", px).unwrap();
            assert_eq!(
                (m.width, m.height, m.data.len()),
                (px as usize, px as usize, (px * px) as usize)
            );
        }
        assert!(rasterize("no-such-icon", 20).is_none());
        assert!(rasterize("mic", 0).is_none());
    }

    #[test]
    fn a_filled_variant_cuts_its_details_out() {
        // The tick of the filled check is cut out of the disc: the centre of
        // the tick is empty while the disc around it is ink.
        let m = rasterize("check-filled", 48).unwrap();
        let at = |x: f32, y: f32| m.data[(y * 2.0) as usize * 48 + (x * 2.0) as usize];
        assert!(at(10.75, 15.0) < 80, "tick is cut out");
        assert!(at(12.0, 5.0) > 200, "disc is filled");
    }
}
