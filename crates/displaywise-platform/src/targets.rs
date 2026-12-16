//! Pure target model of the window switcher: which tiles each display offers,
//! which tile a cursor point hits, and where a window goes. No OS calls.
//!
//! All rectangles are physical pixels in virtual desktop coordinates, so they
//! stay correct on displays with different scale and on displays placed left
//! of or above the primary one (negative coordinates).
//!
//! Each display's work area (the display minus the taskbar) is cut into a 3x3
//! grid of hit zones. Corner zones select quarters, the middle of each edge
//! selects a half, the centre selects the full work area. Halves and quarters
//! can each be turned off; a zone of a disabled kind falls back to the
//! neighbouring kind (corners to the left or right half, edges to full).

use crate::geometry::{logical_to_physical, PxRect};

/// Gap between drawn tiles, in logical points.
pub const TILE_GAP_LOGICAL: f32 = 6.0;

/// Where a window is placed inside a work area.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TileKind {
    Full,
    Left,
    Right,
    Top,
    Bottom,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

/// Which tile kinds are offered. Full is always offered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TileLayout {
    /// Offer left, right, top and bottom halves.
    pub halves: bool,
    /// Offer the four quarters.
    pub quarters: bool,
}

impl Default for TileLayout {
    fn default() -> Self {
        Self {
            halves: true,
            quarters: true,
        }
    }
}

/// One display as the model sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonitorArea {
    /// Full display rectangle.
    pub monitor: PxRect,
    /// Display minus taskbar and docked bars.
    pub work: PxRect,
    /// Effective DPI of the display (96 is 100 percent).
    pub dpi: u32,
}

/// A hit zone and the rectangle a window gets when dropped on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tile {
    /// Index of the display in the list the tiles were built from.
    pub display: usize,
    pub kind: TileKind,
    /// Area that selects this tile.
    pub zone: PxRect,
    /// Rectangle the dropped window gets (the visible frame).
    pub target: PxRect,
}

/// Rectangle a window gets for a tile kind inside a work area.
pub fn target_rect(work: PxRect, kind: TileKind) -> PxRect {
    match kind {
        TileKind::Full => work,
        TileKind::Left => work.grid(2, 1)[0],
        TileKind::Right => work.grid(2, 1)[1],
        TileKind::Top => work.grid(1, 2)[0],
        TileKind::Bottom => work.grid(1, 2)[1],
        TileKind::TopLeft => work.grid(2, 2)[0],
        TileKind::TopRight => work.grid(2, 2)[1],
        TileKind::BottomLeft => work.grid(2, 2)[2],
        TileKind::BottomRight => work.grid(2, 2)[3],
    }
}

/// Tile kind of grid cell (`col`, `row`), both 0 to 2, for a layout.
fn kind_for_cell(col: u32, row: u32, layout: TileLayout) -> TileKind {
    let (left, right) = (col == 0, col == 2);
    let (top, bottom) = (row == 0, row == 2);
    let corner = (left || right) && (top || bottom);
    if corner && layout.quarters {
        return match (left, top) {
            (true, true) => TileKind::TopLeft,
            (false, true) => TileKind::TopRight,
            (true, false) => TileKind::BottomLeft,
            (false, false) => TileKind::BottomRight,
        };
    }
    if !layout.halves {
        return TileKind::Full;
    }
    if left {
        TileKind::Left
    } else if right {
        TileKind::Right
    } else if top {
        TileKind::Top
    } else if bottom {
        TileKind::Bottom
    } else {
        TileKind::Full
    }
}

/// Builds the tiles of every display, display by display, row by row.
pub fn build_tiles(areas: &[MonitorArea], layout: TileLayout) -> Vec<Tile> {
    let mut tiles = Vec::with_capacity(areas.len() * 9);
    for (display, area) in areas.iter().enumerate() {
        for (i, zone) in area.work.grid(3, 3).into_iter().enumerate() {
            let kind = kind_for_cell(i as u32 % 3, i as u32 / 3, layout);
            tiles.push(Tile {
                display,
                kind,
                zone,
                target: target_rect(area.work, kind),
            });
        }
    }
    tiles
}

/// Index of the tile under a point, if any. Points on a taskbar or outside every
/// work area hit nothing.
pub fn hit_test(tiles: &[Tile], x: i32, y: i32) -> Option<usize> {
    tiles.iter().position(|t| t.zone.contains(x, y))
}

/// Index of the display whose full rectangle contains a point.
pub fn display_at(areas: &[MonitorArea], x: i32, y: i32) -> Option<usize> {
    areas.iter().position(|a| a.monitor.contains(x, y))
}

/// Shrinks a zone by half the tile gap (scaled to the display DPI) for drawing,
/// so neighbouring tiles show a visible gap. Never collapses a zone.
pub fn draw_rect(zone: PxRect, dpi: u32) -> PxRect {
    let half = logical_to_physical(TILE_GAP_LOGICAL, dpi) / 2;
    let dx = half.min((zone.width() - 1).max(0) / 2);
    let dy = half.min((zone.height() - 1).max(0) / 2);
    PxRect {
        left: zone.left + dx,
        top: zone.top + dy,
        right: zone.right - dx,
        bottom: zone.bottom - dy,
    }
}

/// Window rectangle (as `SetWindowPos` takes it) that makes the visible frame
/// equal `target`. `outer` is the window rectangle and `visible` the visible
/// frame bounds; their difference is the invisible border the system adds.
pub fn outer_for_visible(target: PxRect, outer: PxRect, visible: PxRect) -> PxRect {
    PxRect {
        left: target.left - (visible.left - outer.left),
        top: target.top - (visible.top - outer.top),
        right: target.right + (outer.right - visible.right),
        bottom: target.bottom + (outer.bottom - visible.bottom),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(x: i32, y: i32, w: u32, h: u32, dpi: u32) -> MonitorArea {
        let monitor = PxRect::from_size(x, y, w, h);
        // 40 px taskbar at the bottom.
        let work = PxRect::from_size(x, y, w, h - 40);
        MonitorArea { monitor, work, dpi }
    }

    fn kind_at(tiles: &[Tile], x: i32, y: i32) -> Option<TileKind> {
        hit_test(tiles, x, y).map(|i| tiles[i].kind)
    }

    #[test]
    fn full_layout_has_nine_zones_per_display_covering_the_work_area() {
        let a = area(0, 0, 1920, 1080, 96);
        let tiles = build_tiles(&[a], TileLayout::default());
        assert_eq!(tiles.len(), 9);
        let covered: i64 = tiles
            .iter()
            .map(|t| t.zone.width() as i64 * t.zone.height() as i64)
            .sum();
        assert_eq!(covered, a.work.width() as i64 * a.work.height() as i64);
    }

    #[test]
    fn default_layout_kinds_by_position() {
        let a = area(0, 0, 1800, 940, 96); // work 1800x900
        let tiles = build_tiles(&[a], TileLayout::default());
        assert_eq!(kind_at(&tiles, 10, 10), Some(TileKind::TopLeft));
        assert_eq!(kind_at(&tiles, 1790, 10), Some(TileKind::TopRight));
        assert_eq!(kind_at(&tiles, 10, 890), Some(TileKind::BottomLeft));
        assert_eq!(kind_at(&tiles, 1790, 890), Some(TileKind::BottomRight));
        assert_eq!(kind_at(&tiles, 10, 450), Some(TileKind::Left));
        assert_eq!(kind_at(&tiles, 1790, 450), Some(TileKind::Right));
        assert_eq!(kind_at(&tiles, 900, 10), Some(TileKind::Top));
        assert_eq!(kind_at(&tiles, 900, 890), Some(TileKind::Bottom));
        assert_eq!(kind_at(&tiles, 900, 450), Some(TileKind::Full));
    }

    #[test]
    fn halves_only_gives_corner_zones_to_left_and_right() {
        let a = area(0, 0, 1800, 940, 96);
        let layout = TileLayout {
            halves: true,
            quarters: false,
        };
        let tiles = build_tiles(&[a], layout);
        assert_eq!(kind_at(&tiles, 10, 10), Some(TileKind::Left));
        assert_eq!(kind_at(&tiles, 1790, 890), Some(TileKind::Right));
        assert_eq!(kind_at(&tiles, 900, 10), Some(TileKind::Top));
        assert_eq!(kind_at(&tiles, 900, 450), Some(TileKind::Full));
        assert!(tiles.iter().all(|t| !matches!(
            t.kind,
            TileKind::TopLeft | TileKind::TopRight | TileKind::BottomLeft | TileKind::BottomRight
        )));
    }

    #[test]
    fn quarters_only_and_nothing() {
        let a = area(0, 0, 1800, 940, 96);
        let q = build_tiles(
            &[a],
            TileLayout {
                halves: false,
                quarters: true,
            },
        );
        assert_eq!(kind_at(&q, 10, 10), Some(TileKind::TopLeft));
        assert_eq!(kind_at(&q, 10, 450), Some(TileKind::Full));
        assert_eq!(kind_at(&q, 900, 10), Some(TileKind::Full));
        let none = build_tiles(
            &[a],
            TileLayout {
                halves: false,
                quarters: false,
            },
        );
        assert!(none.iter().all(|t| t.kind == TileKind::Full));
        assert!(none.iter().all(|t| t.target == a.work));
    }

    #[test]
    fn target_rects_come_from_the_work_area() {
        let work = PxRect::from_size(100, 50, 1000, 600);
        assert_eq!(target_rect(work, TileKind::Full), work);
        assert_eq!(
            target_rect(work, TileKind::Left),
            PxRect::from_size(100, 50, 500, 600)
        );
        assert_eq!(
            target_rect(work, TileKind::Right),
            PxRect::from_size(600, 50, 500, 600)
        );
        assert_eq!(
            target_rect(work, TileKind::Top),
            PxRect::from_size(100, 50, 1000, 300)
        );
        assert_eq!(
            target_rect(work, TileKind::Bottom),
            PxRect::from_size(100, 350, 1000, 300)
        );
        assert_eq!(
            target_rect(work, TileKind::TopLeft),
            PxRect::from_size(100, 50, 500, 300)
        );
        assert_eq!(
            target_rect(work, TileKind::BottomRight),
            PxRect::from_size(600, 350, 500, 300)
        );
    }

    #[test]
    fn odd_sizes_still_tile_without_gaps() {
        let work = PxRect::from_size(0, 0, 1001, 601);
        let l = target_rect(work, TileKind::Left);
        let r = target_rect(work, TileKind::Right);
        assert_eq!(l.right, r.left);
        assert_eq!(r.right, work.right);
        let tl = target_rect(work, TileKind::TopLeft);
        let bl = target_rect(work, TileKind::BottomLeft);
        assert_eq!(tl.bottom, bl.top);
        assert_eq!(bl.bottom, work.bottom);
    }

    #[test]
    fn taskbar_area_and_outside_hit_nothing() {
        let a = area(0, 0, 1800, 940, 96);
        let tiles = build_tiles(&[a], TileLayout::default());
        assert_eq!(hit_test(&tiles, 900, 920), None, "taskbar strip");
        assert_eq!(hit_test(&tiles, -1, 10), None);
        assert_eq!(hit_test(&tiles, 1800, 10), None);
    }

    #[test]
    fn display_left_of_and_above_primary_use_negative_coordinates() {
        let left = area(-1920, 0, 1920, 1080, 96);
        let primary = area(0, 0, 2560, 1440, 144);
        let above = area(0, -1080, 1920, 1080, 96);
        let areas = [left, primary, above];
        let tiles = build_tiles(&areas, TileLayout::default());
        assert_eq!(tiles.len(), 27);
        // Left display: cursor near its left edge selects its left-side zone.
        let i = hit_test(&tiles, -1910, 500).unwrap();
        assert_eq!(tiles[i].display, 0);
        assert_eq!(tiles[i].kind, TileKind::Left);
        assert_eq!(tiles[i].target, PxRect::from_size(-1920, 0, 960, 1040));
        // Above display: top-right corner.
        let i = hit_test(&tiles, 1910, -1070).unwrap();
        assert_eq!(tiles[i].display, 2);
        assert_eq!(tiles[i].kind, TileKind::TopRight);
        assert_eq!(tiles[i].target, PxRect::from_size(960, -1080, 960, 520));
        // Primary: full in the middle.
        let i = hit_test(&tiles, 1280, 700).unwrap();
        assert_eq!(tiles[i].display, 1);
        assert_eq!(tiles[i].kind, TileKind::Full);
    }

    #[test]
    fn no_zone_overlaps_a_zone_of_another_display() {
        let areas = [
            area(-1920, 0, 1920, 1080, 96),
            area(0, 0, 2560, 1440, 192),
            area(2560, -200, 1280, 1024, 120),
        ];
        let tiles = build_tiles(&areas, TileLayout::default());
        for (i, a) in tiles.iter().enumerate() {
            for b in &tiles[i + 1..] {
                let overlap = a.zone.left < b.zone.right
                    && b.zone.left < a.zone.right
                    && a.zone.top < b.zone.bottom
                    && b.zone.top < a.zone.bottom;
                assert!(!overlap, "{a:?} overlaps {b:?}");
            }
        }
    }

    #[test]
    fn display_lookup_uses_full_rectangles() {
        let areas = [area(-1920, 0, 1920, 1080, 96), area(0, 0, 2560, 1440, 144)];
        assert_eq!(display_at(&areas, -5, 5), Some(0));
        assert_eq!(display_at(&areas, 0, 1070), Some(1));
        assert_eq!(display_at(&areas, 0, 1500), None);
        // The taskbar strip belongs to a display but to no tile.
        assert_eq!(display_at(&areas, -100, 1070), Some(0));
    }

    #[test]
    fn draw_gap_scales_with_dpi_and_never_collapses() {
        let zone = PxRect::from_size(0, 0, 600, 400);
        let at96 = draw_rect(zone, 96);
        let at192 = draw_rect(zone, 192);
        assert_eq!(at96.left, 3);
        assert_eq!(at192.left, 6);
        assert_eq!(at96.right, 597);
        let tiny = draw_rect(PxRect::from_size(10, 10, 2, 2), 192);
        assert!(tiny.width() > 0 && tiny.height() > 0);
        let empty = draw_rect(PxRect::from_size(10, 10, 0, 0), 192);
        assert_eq!((empty.width(), empty.height()), (0, 0));
    }

    #[test]
    fn outer_rect_compensates_invisible_borders() {
        // Typical window: 7 px invisible border left, right and bottom, none on top.
        let outer = PxRect::from_size(93, 100, 814, 607);
        let visible = PxRect::from_size(100, 100, 800, 600);
        let target = PxRect::from_size(-1920, 0, 960, 1040);
        let want = outer_for_visible(target, outer, visible);
        assert_eq!(want, PxRect::from_size(-1927, 0, 974, 1047));
        // Without borders the rectangle is unchanged.
        assert_eq!(outer_for_visible(target, visible, visible), target);
    }
}
