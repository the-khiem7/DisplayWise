//! Pure rectangle and DPI math for overlay placement. No OS calls.

/// Reference DPI at 100 percent scale.
pub const BASE_DPI: u32 = 96;

/// A rectangle in physical pixels. `right` and `bottom` are exclusive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PxRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl PxRect {
    /// Builds a rectangle from origin and size.
    pub fn from_size(x: i32, y: i32, width: u32, height: u32) -> Self {
        Self {
            left: x,
            top: y,
            right: x + width as i32,
            bottom: y + height as i32,
        }
    }

    pub fn width(&self) -> i32 {
        self.right - self.left
    }

    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }

    /// True when the point lies inside the rectangle.
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }

    /// Splits the rectangle into `cols` x `rows` equal tiles, row by row.
    /// The last column and row absorb the remainder so tiles cover the whole area.
    pub fn grid(&self, cols: u32, rows: u32) -> Vec<PxRect> {
        if cols == 0 || rows == 0 {
            return Vec::new();
        }
        let (w, h) = (self.width(), self.height());
        let edge = |origin: i32, total: i32, n: u32, i: u32| origin + total * i as i32 / n as i32;
        let mut tiles = Vec::with_capacity((cols * rows) as usize);
        for r in 0..rows {
            for c in 0..cols {
                tiles.push(PxRect {
                    left: edge(self.left, w, cols, c),
                    top: edge(self.top, h, rows, r),
                    right: edge(self.left, w, cols, c + 1),
                    bottom: edge(self.top, h, rows, r + 1),
                });
            }
        }
        tiles
    }
}

/// Scale in percent for an effective DPI value (96 is 100 percent).
pub fn scale_percent(dpi: u32) -> u32 {
    (dpi as u64 * 100 / BASE_DPI as u64) as u32
}

/// Converts logical points to physical pixels at the given DPI, rounding to nearest.
pub fn logical_to_physical(value: f32, dpi: u32) -> i32 {
    (value * dpi as f32 / BASE_DPI as f32).round() as i32
}

/// Converts physical pixels to logical points at the given DPI.
pub fn physical_to_logical(value: i32, dpi: u32) -> f32 {
    value as f32 * BASE_DPI as f32 / dpi as f32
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

    #[test]
    fn size_and_contains() {
        let r = PxRect::from_size(-1920, 0, 1920, 1080);
        assert_eq!((r.width(), r.height()), (1920, 1080));
        assert!(r.contains(-1920, 0));
        assert!(!r.contains(0, 0), "right edge is exclusive");
        assert!(!r.contains(-1, 1080), "bottom edge is exclusive");
    }

    #[test]
    fn halves_and_quarters_cover_area() {
        let r = PxRect::from_size(100, 50, 1001, 601);
        for (c, rows) in [(2, 1), (1, 2), (2, 2)] {
            let tiles = r.grid(c, rows);
            assert_eq!(tiles.len(), (c * rows) as usize);
            let area: i64 = tiles
                .iter()
                .map(|t| t.width() as i64 * t.height() as i64)
                .sum();
            assert_eq!(area, r.width() as i64 * r.height() as i64);
        }
    }

    #[test]
    fn grid_zero_is_empty() {
        assert!(PxRect::from_size(0, 0, 10, 10).grid(0, 2).is_empty());
    }

    #[test]
    fn scale_values() {
        assert_eq!(scale_percent(96), 100);
        assert_eq!(scale_percent(110), 114);
        assert_eq!(scale_percent(144), 150);
        assert_eq!(scale_percent(192), 200);
    }

    #[test]
    fn dpi_round_trip() {
        for dpi in [96, 110, 144, 192] {
            let px = logical_to_physical(1000.0, dpi);
            let back = physical_to_logical(px, dpi);
            assert!((back - 1000.0).abs() < 1.0, "dpi {dpi}: {back}");
        }
        assert_eq!(logical_to_physical(100.0, 144), 150);
    }

    #[test]
    fn outer_rect_compensates_invisible_borders() {
        let outer = PxRect::from_size(93, 100, 814, 607);
        let visible = PxRect::from_size(100, 100, 800, 600);
        let target = PxRect::from_size(0, 0, 960, 540);
        let want = outer_for_visible(target, outer, visible);
        assert_eq!(want, PxRect::from_size(-7, 0, 974, 547));
        assert_eq!(outer_for_visible(target, visible, visible), target);
    }
}
