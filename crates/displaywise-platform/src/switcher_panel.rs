//! Pure model of the window switcher panel: where the panel sits next to the
//! cursor, which layout region or display button a point hits, which display is
//! the target, where the target preview goes and where a dropped window goes.
//! No OS calls.
//!
//! All rectangles are physical pixels in virtual desktop coordinates, so the
//! model is right on displays with different scale and on displays placed left
//! of or above the primary one (negative coordinates).
//!
//! The panel is a stack of two tight cards under the cursor. The upper one holds a
//! button per display (one button with one display). The lower one holds three
//! layout boxes drawn as small screens: four quarters, left and right halves,
//! top and bottom halves. Together they offer eight drop regions.

use crate::geometry::{logical_to_physical, PxRect, BASE_DPI};

/// Width of a layout box in logical points.
pub const BOX_W: f32 = 90.0;
/// Height of a layout box in logical points.
pub const BOX_H: f32 = 54.0;
/// Gap between layout boxes and between display buttons.
pub const GAP: f32 = 6.0;
/// Horizontal inset inside the layout card: 6 points of padding and the 1 point border.
pub const LAYOUT_PAD_X: f32 = 7.0;
/// Vertical inset inside the layout card: 6 points of padding and the 1 point border.
pub const LAYOUT_PAD_Y: f32 = 7.0;
/// Width of a display button.
pub const BUTTON_W: f32 = 106.0;
/// Height of a display button.
pub const BUTTON_H: f32 = 54.0;
/// Inset inside the display card: 6 points of padding and the 1 point border.
pub const DISPLAY_PAD: f32 = 7.0;
/// Distance between the display card and the layout card.
pub const CARD_GAP: f32 = 4.0;
/// Distance from the cursor down to the top of the panel.
pub const BELOW_CURSOR: f32 = 48.0;
/// Distance from the bottom of the panel up to the cursor when it is flipped above.
pub const ABOVE_CURSOR: f32 = 24.0;
/// Smallest distance between the panel and every edge of the work area.
pub const EDGE_MARGIN: f32 = 16.0;
/// Distance between a preview rectangle and the target position it stands for.
pub const PREVIEW_INSET: f32 = 12.0;
/// Movement in physical pixels before the panel appears.
pub const MOVE_THRESHOLD_PX: i32 = 4;
/// Distance of a number badge from the lower left corner of its work area.
pub const BADGE_MARGIN: f32 = 21.0;
/// Width of a number badge.
pub const BADGE_W: f32 = 101.0;
/// Height of a number badge.
pub const BADGE_H: f32 = 78.0;

/// One display as the panel model sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DisplayArea {
    /// Display number shown in the number badge and on its button.
    pub number: u32,
    /// Full display rectangle.
    pub monitor: PxRect,
    /// Display minus taskbar and docked bars.
    pub work: PxRect,
    /// Effective DPI of the display (96 is 100 percent).
    pub dpi: u32,
}

/// The number Windows shows for a display, taken from its device name. The
/// device names are `\\.\DISPLAY1`, `\\.\DISPLAY2` and so on; the number in
/// the display settings and in the identify overlay follows the same numbering.
/// Returns None for a name that does not end in a number.
pub fn display_number(device_name: &str) -> Option<u32> {
    let digits: String = device_name
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit())
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    if digits.is_empty() || !device_name.to_ascii_uppercase().contains("DISPLAY") {
        return None;
    }
    digits.parse().ok().filter(|n| *n > 0)
}

/// One of the eight drop regions of the layout row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Region {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    Left,
    Right,
    Top,
    Bottom,
}

impl Region {
    /// Every region, in the order of the boxes (quarters, left and right, top and bottom).
    pub const ALL: [Region; 8] = [
        Region::TopLeft,
        Region::TopRight,
        Region::BottomLeft,
        Region::BottomRight,
        Region::Left,
        Region::Right,
        Region::Top,
        Region::Bottom,
    ];

    /// Index of the layout box that holds the region (0 quarters, 1 left and right, 2 top and bottom).
    pub fn box_index(self) -> usize {
        match self {
            Region::TopLeft | Region::TopRight | Region::BottomLeft | Region::BottomRight => 0,
            Region::Left | Region::Right => 1,
            Region::Top | Region::Bottom => 2,
        }
    }

    /// The part of a rectangle this region stands for. Used both for the window
    /// target inside a work area and for the cell inside a layout box.
    pub fn part_of(self, area: PxRect) -> PxRect {
        match self {
            Region::TopLeft => area.grid(2, 2)[0],
            Region::TopRight => area.grid(2, 2)[1],
            Region::BottomLeft => area.grid(2, 2)[2],
            Region::BottomRight => area.grid(2, 2)[3],
            Region::Left => area.grid(2, 1)[0],
            Region::Right => area.grid(2, 1)[1],
            Region::Top => area.grid(1, 2)[0],
            Region::Bottom => area.grid(1, 2)[1],
        }
    }
}

/// What a point on the panel selects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    /// A layout region.
    Region(Region),
    /// The button of the display at this index of the display list.
    Display(usize),
}

/// Where the panel is and what it is made of, in physical pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PanelGeometry {
    /// Index of the display that holds the cursor; the panel is sized by its
    /// DPI and kept inside its work area.
    pub holder: usize,
    /// Index of the display that holds the dragged window: the first target.
    pub window_display: usize,
    /// DPI the panel is scaled with (the DPI of the holding display).
    pub dpi: u32,
    /// True when the panel sits above the cursor because there was no room below.
    pub flipped: bool,
    /// Smallest rectangle around both cards, without shadow.
    pub bounds: PxRect,
    /// Card with the display buttons (always present, one button per display).
    pub display_card: PxRect,
    /// Button of each display (index in the display list), left to right.
    pub buttons: Vec<(usize, PxRect)>,
    /// Card with the three layout boxes.
    pub layout_card: PxRect,
    /// The three layout boxes: quarters, left and right, top and bottom.
    pub boxes: [PxRect; 3],
}

fn px(logical: f32, dpi: u32) -> i32 {
    logical_to_physical(logical, dpi)
}

/// Size of a rectangle's overlap with another, in pixels squared.
fn overlap_area(a: PxRect, b: PxRect) -> i64 {
    let w = (a.right.min(b.right) - a.left.max(b.left)).max(0) as i64;
    let h = (a.bottom.min(b.bottom) - a.top.max(b.top)).max(0) as i64;
    w * h
}

/// Index of the display that holds a window: the one with the largest overlap,
/// or the one nearest to the window centre when the window is on no display.
pub fn holding_display(areas: &[DisplayArea], window: PxRect) -> Option<usize> {
    if areas.is_empty() {
        return None;
    }
    let best = areas
        .iter()
        .enumerate()
        .map(|(i, a)| (i, overlap_area(a.monitor, window)))
        .max_by_key(|(i, o)| (*o, std::cmp::Reverse(*i)))
        .filter(|(_, o)| *o > 0)
        .map(|(i, _)| i);
    if best.is_some() {
        return best;
    }
    nearest_display(
        areas,
        (window.left + window.right) / 2,
        (window.top + window.bottom) / 2,
    )
}

fn nearest_display(areas: &[DisplayArea], x: i32, y: i32) -> Option<usize> {
    areas
        .iter()
        .enumerate()
        .min_by_key(|(_, a)| {
            let dx = (x as i64 - ((a.monitor.left + a.monitor.right) as i64 / 2)).abs();
            let dy = (y as i64 - ((a.monitor.top + a.monitor.bottom) as i64 / 2)).abs();
            dx * dx + dy * dy
        })
        .map(|(i, _)| i)
}

/// Index of the display under a point, or the nearest one.
pub fn display_at(areas: &[DisplayArea], x: i32, y: i32) -> Option<usize> {
    areas
        .iter()
        .position(|a| a.monitor.contains(x, y))
        .or_else(|| nearest_display(areas, x, y))
}

/// True when the window moved far enough from where the move started for the
/// panel to appear: at least [`MOVE_THRESHOLD_PX`] physical pixels, measured as
/// a straight distance between the two top left corners.
pub fn moved_enough(start: (i32, i32), now: (i32, i32)) -> bool {
    let (dx, dy) = ((now.0 - start.0) as i64, (now.1 - start.1) as i64);
    dx * dx + dy * dy >= (MOVE_THRESHOLD_PX as i64) * (MOVE_THRESHOLD_PX as i64)
}

/// Builds the panel for a drag. The panel is centred horizontally under the
/// cursor with its top [`BELOW_CURSOR`] points below it. When it does not fit
/// below, it flips so that its bottom is [`ABOVE_CURSOR`] points above the
/// cursor. Then it is kept at least [`EDGE_MARGIN`] points inside the work
/// area of the display that holds the cursor. The display card is on top, the
/// layout card below it with a small gap between. `window` is the visible
/// frame of the window when the panel appears; it decides the first target.
pub fn panel_geometry(
    areas: &[DisplayArea],
    cursor: (i32, i32),
    window: PxRect,
) -> Option<PanelGeometry> {
    let holder = display_at(areas, cursor.0, cursor.1)?;
    let window_display = holding_display(areas, window).unwrap_or(holder);
    let dpi = areas[holder].dpi;
    let work = areas[holder].work;
    let n = areas.len() as i32;

    let box_w = px(BOX_W, dpi);
    let box_h = px(BOX_H, dpi);
    let gap = px(GAP, dpi);
    let pad_x = px(LAYOUT_PAD_X, dpi);
    let pad_y = px(LAYOUT_PAD_Y, dpi);
    let layout_w = 3 * box_w + 2 * gap + 2 * pad_x;
    let layout_h = box_h + 2 * pad_y;
    let btn_w = px(BUTTON_W, dpi);
    let btn_h = px(BUTTON_H, dpi);
    let dpad = px(DISPLAY_PAD, dpi);
    let display_w = n * btn_w + (n - 1).max(0) * gap + 2 * dpad;
    let display_h = btn_h + 2 * dpad;
    let card_gap = px(CARD_GAP, dpi);
    let total_w = layout_w.max(display_w);
    let total_h = display_h + card_gap + layout_h;
    let margin = px(EDGE_MARGIN, dpi);

    // Vertical: below the cursor, or flipped above it when it does not fit.
    let mut top = cursor.1 + px(BELOW_CURSOR, dpi);
    let mut flipped = false;
    if top + total_h > work.bottom - margin {
        top = cursor.1 - px(ABOVE_CURSOR, dpi) - total_h;
        flipped = true;
    }
    let max_top = work.bottom - margin - total_h;
    top = top.min(max_top).max(work.top + margin);

    // Horizontal: centred under the cursor, kept inside the work area.
    let mut left = cursor.0 - total_w / 2;
    let max_left = work.right - margin - total_w;
    left = left.min(max_left).max(work.left + margin);
    let cx = left + total_w / 2;

    let display_card =
        PxRect::from_size(cx - display_w / 2, top, display_w as u32, display_h as u32);
    let layout_card = PxRect::from_size(
        cx - layout_w / 2,
        display_card.bottom + card_gap,
        layout_w as u32,
        layout_h as u32,
    );
    let bounds = PxRect {
        left: display_card.left.min(layout_card.left),
        top: display_card.top,
        right: display_card.right.max(layout_card.right),
        bottom: layout_card.bottom,
    };
    let boxes = [0, 1, 2].map(|i| {
        PxRect::from_size(
            layout_card.left + pad_x + i * (box_w + gap),
            layout_card.top + pad_y,
            box_w as u32,
            box_h as u32,
        )
    });
    let buttons = (0..n)
        .map(|i| {
            (
                i as usize,
                PxRect::from_size(
                    display_card.left + dpad + i * (btn_w + gap),
                    display_card.top + dpad,
                    btn_w as u32,
                    btn_h as u32,
                ),
            )
        })
        .collect();

    Some(PanelGeometry {
        holder,
        window_display,
        dpi,
        flipped,
        bounds,
        display_card,
        buttons,
        layout_card,
        boxes,
    })
}

impl PanelGeometry {
    /// The region or display button under a point, if any.
    pub fn hit(&self, x: i32, y: i32) -> Option<Hit> {
        for (i, b) in self.boxes.iter().enumerate() {
            if !b.contains(x, y) {
                continue;
            }
            return Region::ALL
                .iter()
                .copied()
                .filter(|r| r.box_index() == i)
                .find(|r| r.part_of(*b).contains(x, y))
                .map(Hit::Region);
        }
        self.buttons
            .iter()
            .find(|(_, r)| r.contains(x, y))
            .map(|(i, _)| Hit::Display(*i))
    }

    /// The cell a region fills inside its layout box.
    pub fn region_cell(&self, region: Region) -> PxRect {
        region.part_of(self.boxes[region.box_index()])
    }

    /// True when a point is on the panel (a card, not only a button or a box).
    pub fn contains(&self, x: i32, y: i32) -> bool {
        self.layout_card.contains(x, y) || self.display_card.contains(x, y)
    }
}

/// The target display after the cursor was over `hit`. Hovering a display
/// button makes that display the target and it stays the target until another
/// button is hovered, so the cursor can travel on to a layout region.
pub fn next_target(current: usize, hit: Option<Hit>) -> usize {
    match hit {
        Some(Hit::Display(i)) => i,
        _ => current,
    }
}

/// Shrinks a rectangle by `d` pixels on every side, never below one pixel.
fn inset(r: PxRect, d: i32) -> PxRect {
    let dx = d.min((r.width() - 1).max(0) / 2);
    let dy = d.min((r.height() - 1).max(0) / 2);
    PxRect {
        left: r.left + dx,
        top: r.top + dy,
        right: r.right - dx,
        bottom: r.bottom - dy,
    }
}

/// The preview shown while the cursor is over `hit`, and the display it is on:
/// the target position of a layout region on the target display, or the whole
/// work area of a hovered display button, inset by [`PREVIEW_INSET`] points of
/// that display. None when the cursor is over nothing.
pub fn preview_rect(
    areas: &[DisplayArea],
    target: usize,
    hit: Option<Hit>,
) -> Option<(usize, PxRect)> {
    let (display, rect) = match hit? {
        Hit::Region(r) => (target, r.part_of(areas.get(target)?.work)),
        Hit::Display(i) => (i, areas.get(i)?.work),
    };
    let d = px(PREVIEW_INSET, areas[display].dpi);
    Some((display, inset(rect, d)))
}

/// Rectangle (the visible frame) a window gets when moved to another display:
/// the same size as seen by the eye (scaled by the ratio of the two display DPI
/// values), shrunk to fit the work area, with the same relative position, and
/// kept inside the work area.
pub fn move_to_display(window: PxRect, from: &DisplayArea, to: &DisplayArea) -> PxRect {
    let ratio = to.dpi as f64 / from.dpi.max(1) as f64;
    let w = ((window.width() as f64 * ratio).round() as i32).clamp(1, to.work.width().max(1));
    let h = ((window.height() as f64 * ratio).round() as i32).clamp(1, to.work.height().max(1));
    let rel = |pos: i32, from_origin: i32, from_len: i32, to_origin: i32, to_len: i32| {
        let f = (pos - from_origin) as f64 / from_len.max(1) as f64;
        to_origin + (f * to_len as f64).round() as i32
    };
    let left = rel(
        window.left,
        from.work.left,
        from.work.width(),
        to.work.left,
        to.work.width(),
    )
    .clamp(to.work.left, (to.work.right - w).max(to.work.left));
    let top = rel(
        window.top,
        from.work.top,
        from.work.height(),
        to.work.top,
        to.work.height(),
    )
    .clamp(to.work.top, (to.work.bottom - h).max(to.work.top));
    PxRect::from_size(left, top, w as u32, h as u32)
}

/// What a drop does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropAction {
    /// The window is left where it was dropped.
    Stay,
    /// The window gets this rectangle (visible frame).
    Place(PxRect),
    /// The window is first placed at `restore` (its restored size, on the target
    /// display) and then maximized there; `display` is the target work area.
    Maximize { restore: PxRect, display: PxRect },
}

/// Decides a drop. A layout region places the window in that layout on the
/// target display; a display button moves it to that display and maximizes it;
/// anything else leaves it. `window` is the visible frame at the drop.
pub fn drop_action(
    areas: &[DisplayArea],
    target: usize,
    hit: Option<Hit>,
    window: PxRect,
) -> DropAction {
    match hit {
        Some(Hit::Region(r)) => areas
            .get(target)
            .map_or(DropAction::Stay, |a| DropAction::Place(r.part_of(a.work))),
        Some(Hit::Display(i)) => {
            let to = areas.get(i);
            let from = holding_display(areas, window).and_then(|h| areas.get(h));
            match (from, to) {
                (Some(from), Some(to)) => DropAction::Maximize {
                    restore: move_to_display(window, from, to),
                    display: to.work,
                },
                _ => DropAction::Stay,
            }
        }
        None => DropAction::Stay,
    }
}

/// Rectangle of the number badge of a display: lower left of its work area.
pub fn badge_rect(area: &DisplayArea) -> PxRect {
    let w = px(BADGE_W, area.dpi);
    let h = px(BADGE_H, area.dpi);
    let m = px(BADGE_MARGIN, area.dpi);
    PxRect::from_size(
        area.work.left + m,
        area.work.bottom - m - h,
        w as u32,
        h as u32,
    )
}

/// Scale as a plain ratio, for drawing code that works in logical points.
pub fn scale(dpi: u32) -> f32 {
    dpi as f32 / BASE_DPI as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(number: u32, x: i32, y: i32, w: u32, h: u32, dpi: u32) -> DisplayArea {
        let monitor = PxRect::from_size(x, y, w, h);
        DisplayArea {
            number,
            monitor,
            work: monitor,
            dpi,
        }
    }

    fn one() -> Vec<DisplayArea> {
        vec![area(1, 0, 0, 1920, 1080, 96)]
    }

    fn one_at(dpi: u32) -> Vec<DisplayArea> {
        vec![area(1, 0, 0, 1920, 1080, dpi)]
    }

    /// Display 1 primary at 100 percent, display 2 to its right at 150 percent.
    fn side_by_side() -> Vec<DisplayArea> {
        vec![
            area(1, 0, 0, 1920, 1080, 96),
            area(2, 1920, 0, 1920, 1080, 144),
        ]
    }

    fn win(x: i32, y: i32, w: u32, h: u32) -> PxRect {
        PxRect::from_size(x, y, w, h)
    }

    fn inside(inner: PxRect, outer: PxRect) -> bool {
        inner.left >= outer.left
            && inner.top >= outer.top
            && inner.right <= outer.right
            && inner.bottom <= outer.bottom
    }

    fn margin_ok(g: &PanelGeometry, work: PxRect, m: i32) -> bool {
        g.bounds.left - work.left >= m
            && g.bounds.top - work.top >= m
            && work.right - g.bounds.right >= m
            && work.bottom - g.bounds.bottom >= m
    }

    fn centre_x(r: PxRect) -> i32 {
        (r.left + r.right) / 2
    }

    const W: PxRect = PxRect {
        left: 600,
        top: 400,
        right: 1300,
        bottom: 900,
    };

    #[test]
    fn display_numbers_come_from_the_device_name() {
        assert_eq!(display_number(r"\\.\DISPLAY1"), Some(1));
        assert_eq!(display_number(r"\\.\DISPLAY12"), Some(12));
        assert_eq!(display_number(r"\\.\display3"), Some(3));
        assert_eq!(display_number(r"\\.\DISPLAY"), None);
        assert_eq!(display_number("Generic"), None);
        assert_eq!(display_number(r"\\.\DISPLAY0"), None);
    }

    #[test]
    fn sizes_follow_the_tight_panel_spec() {
        let g = panel_geometry(&one(), (900, 300), W).unwrap();
        for b in g.boxes {
            assert_eq!((b.width(), b.height()), (90, 54));
        }
        assert_eq!(g.buttons[0].1.width(), 106);
        assert_eq!(g.buttons[0].1.height(), 54);
        assert_eq!(g.layout_card.width(), 3 * 90 + 2 * 6 + 12 + 2);
        assert_eq!(g.display_card.width(), 106 + 12 + 2);
        assert_eq!(g.display_card.height(), 54 + 12 + 2);
        // At 150 percent every size grows by the scale.
        let g = panel_geometry(&one_at(144), (900, 300), W).unwrap();
        assert_eq!((g.boxes[0].width(), g.boxes[0].height()), (135, 81));
        assert_eq!((g.buttons[0].1.width(), g.buttons[0].1.height()), (159, 81));
    }

    #[test]
    fn card_sizes_at_100_120_150_and_180_percent() {
        // (dpi, box w, box h, button w, layout card w, display card w, card h)
        for (dpi, bw, bh, btw, lw, dw, ch) in [
            (96, 90, 54, 106, 296, 120, 68),
            (120, 113, 68, 133, 373, 151, 86),
            (144, 135, 81, 159, 445, 181, 103),
            (172, 161, 97, 190, 531, 216, 123),
        ] {
            let g = panel_geometry(&one_at(dpi), (900, 300), W).unwrap();
            assert_eq!(
                (g.boxes[0].width(), g.boxes[0].height()),
                (bw, bh),
                "dpi {dpi}"
            );
            assert_eq!(g.buttons[0].1.width(), btw, "dpi {dpi}");
            assert_eq!(g.layout_card.width(), lw, "dpi {dpi}");
            assert_eq!(g.display_card.width(), dw, "dpi {dpi}");
            assert_eq!(g.layout_card.height(), ch, "dpi {dpi}");
            assert_eq!(g.display_card.height(), ch, "dpi {dpi}");
        }
    }

    #[test]
    fn one_display_has_one_button_and_the_layout_row() {
        let g = panel_geometry(&one(), (900, 300), W).unwrap();
        assert_eq!(g.buttons.len(), 1);
        assert_eq!(g.buttons[0].0, 0);
        assert!(g.display_card.bottom <= g.layout_card.top);
        assert_eq!(g.holder, 0);
        assert_eq!(g.window_display, 0);
    }

    #[test]
    fn clone_mode_is_one_display() {
        // Duplicated displays are listed once by the system.
        let g = panel_geometry(&one(), (400, 300), W).unwrap();
        assert_eq!(g.buttons.len(), 1);
    }

    #[test]
    fn the_panel_is_centred_under_the_cursor_48_points_below() {
        let g = panel_geometry(&one(), (900, 300), W).unwrap();
        assert_eq!(g.bounds.top, 300 + 48);
        assert!((centre_x(g.bounds) - 900).abs() <= 1);
        assert!((centre_x(g.display_card) - 900).abs() <= 1);
        assert!((centre_x(g.layout_card) - 900).abs() <= 1);
        assert!(!g.flipped);
    }

    #[test]
    fn the_cards_stack_with_a_4_point_gap_and_do_not_overlap() {
        let g = panel_geometry(&one(), (900, 300), W).unwrap();
        assert_eq!(g.layout_card.top - g.display_card.bottom, 4);
        for (_, b) in &g.buttons {
            assert!(inside(*b, g.display_card));
        }
        for b in g.boxes {
            assert!(inside(b, g.layout_card));
        }
    }

    #[test]
    fn placement_scales_with_the_display() {
        for (dpi, below) in [(96, 48), (120, 60), (144, 72), (172, 86)] {
            let g = panel_geometry(&one_at(dpi), (900, 200), W).unwrap();
            assert_eq!(g.bounds.top - 200, below, "dpi {dpi}");
            assert!((centre_x(g.bounds) - 900).abs() <= 1, "dpi {dpi}");
        }
    }

    #[test]
    fn near_the_bottom_the_panel_flips_above_the_cursor() {
        let a = one();
        let g = panel_geometry(&a, (900, 1000), W).unwrap();
        assert!(g.flipped);
        assert_eq!(g.bounds.bottom, 1000 - 24);
        assert!(margin_ok(&g, a[0].work, 16));
        // At 150 percent the gap above the cursor is 36 px.
        let b = one_at(144);
        let g = panel_geometry(&b, (900, 1000), W).unwrap();
        assert!(g.flipped);
        assert_eq!(g.bounds.bottom, 1000 - 36);
    }

    #[test]
    fn the_flip_happens_only_when_the_panel_would_cross_the_bottom_margin() {
        let a = one();
        let g = panel_geometry(&a, (900, 500), W).unwrap();
        let h = g.bounds.height();
        // Largest cursor y that still fits below: top = y + 48, bottom = y + 48 + h <= 1080 - 16.
        let y_fit = 1080 - 16 - h - 48;
        assert!(!panel_geometry(&a, (900, y_fit), W).unwrap().flipped);
        assert!(panel_geometry(&a, (900, y_fit + 1), W).unwrap().flipped);
    }

    #[test]
    fn the_panel_keeps_16_points_from_every_edge_of_the_work_area() {
        let a = one();
        let work = a[0].work;
        for cursor in [
            (0, 0),
            (1919, 0),
            (0, 1079),
            (1919, 1079),
            (5, 540),
            (1915, 540),
            (960, 2),
            (960, 1078),
        ] {
            let g = panel_geometry(&a, cursor, W).unwrap();
            assert!(margin_ok(&g, work, 16), "cursor {cursor:?}: {:?}", g.bounds);
        }
        let b = one_at(144);
        for cursor in [(0, 0), (1919, 1079), (0, 1079), (1919, 0)] {
            let g = panel_geometry(&b, cursor, W).unwrap();
            assert!(margin_ok(&g, work, 24), "cursor {cursor:?}: {:?}", g.bounds);
        }
    }

    #[test]
    fn near_the_top_the_panel_stays_below_the_cursor() {
        let g = panel_geometry(&one(), (900, 5), W).unwrap();
        assert!(!g.flipped);
        assert_eq!(g.bounds.top, 5 + 48);
    }

    #[test]
    fn the_cursor_display_decides_placement_and_the_window_display_the_first_target() {
        let a = side_by_side();
        // Window on display 1, cursor already on display 2 when the panel appears.
        let g = panel_geometry(&a, (2400, 300), win(1000, 200, 900, 500)).unwrap();
        assert_eq!(g.holder, 1);
        assert_eq!(g.window_display, 0);
        assert_eq!(g.dpi, 144);
        assert!(inside(g.bounds, a[1].work));
        assert_eq!(g.bounds.top, 300 + 72);
    }

    #[test]
    fn a_cursor_on_no_display_uses_the_nearest() {
        let a = side_by_side();
        let g = panel_geometry(&a, (9000, 300), win(1000, 200, 900, 500)).unwrap();
        assert_eq!(g.holder, 1);
        assert!(inside(g.bounds, a[1].work));
    }

    #[test]
    fn a_window_partly_off_screen_still_gets_a_panel_inside_the_display() {
        let a = one();
        let g = panel_geometry(&a, (30, 400), win(-300, 380, 700, 400)).unwrap();
        assert_eq!(g.window_display, 0);
        assert!(margin_ok(&g, a[0].work, 16));
    }

    #[test]
    fn displays_left_of_and_above_the_primary_use_negative_coordinates() {
        let a = vec![
            area(1, 0, 0, 1920, 1080, 96),
            area(2, -1600, 0, 1600, 900, 96),
            area(3, 0, -1080, 1920, 1080, 96),
        ];
        let g = panel_geometry(&a, (-800, 300), win(-1200, 200, 700, 400)).unwrap();
        assert_eq!(g.holder, 1);
        assert!(inside(g.bounds, a[1].work));
        assert_eq!(g.buttons.len(), 3);
        let g = panel_geometry(&a, (500, -1070), win(300, -1080, 700, 400)).unwrap();
        assert_eq!(g.holder, 2);
        assert!(margin_ok(&g, a[2].work, 16));
    }

    #[test]
    fn a_taskbar_on_any_side_is_kept_out_of_the_panel() {
        for work in [
            PxRect::from_size(0, 0, 1920, 1040),
            PxRect::from_size(0, 40, 1920, 1040),
            PxRect::from_size(48, 0, 1872, 1080),
            PxRect::from_size(0, 0, 1872, 1080),
        ] {
            let mut a = one();
            a[0].work = work;
            for cursor in [(10, 10), (1910, 1070), (960, 540)] {
                let g = panel_geometry(&a, cursor, W).unwrap();
                assert!(margin_ok(&g, work, 16), "work {work:?} cursor {cursor:?}");
            }
        }
    }

    #[test]
    fn mixed_scale_sizes_the_panel_by_the_cursor_display() {
        let a = side_by_side();
        let g1 = panel_geometry(&a, (900, 300), W).unwrap();
        let g2 = panel_geometry(&a, (2800, 300), W).unwrap();
        assert_eq!((g1.holder, g2.holder), (0, 1));
        assert_eq!(g1.layout_card.width(), 296);
        assert_eq!(g2.layout_card.width(), 445);
    }

    #[test]
    fn the_panel_appears_only_after_4_pixels_of_movement() {
        assert!(!moved_enough((100, 100), (100, 100)));
        assert!(!moved_enough((100, 100), (103, 100)));
        assert!(!moved_enough((100, 100), (102, 102)));
        assert!(moved_enough((100, 100), (104, 100)));
        assert!(moved_enough((100, 100), (100, 96)));
        assert!(moved_enough((100, 100), (103, 103)));
        assert!(moved_enough((-50, -50), (-54, -50)));
    }

    #[test]
    fn eight_regions_are_hit_inside_their_boxes() {
        let g = panel_geometry(&one(), (900, 300), W).unwrap();
        for region in Region::ALL {
            let cell = g.region_cell(region);
            let (cx, cy) = ((cell.left + cell.right) / 2, (cell.top + cell.bottom) / 2);
            assert_eq!(g.hit(cx, cy), Some(Hit::Region(region)), "{region:?}");
        }
        let gap_x = g.boxes[0].right + 2;
        assert_eq!(g.hit(gap_x, g.boxes[0].top + 5), None);
        assert_eq!(g.hit(g.layout_card.left + 1, g.layout_card.top + 1), None);
        assert_eq!(
            g.hit(900, 300),
            None,
            "the cursor point itself is not on the panel"
        );
        let b = g.boxes[1];
        assert_eq!(g.hit(b.right, (b.top + b.bottom) / 2), None);
    }

    #[test]
    fn display_buttons_are_hit_and_labelled_by_list_index() {
        let g = panel_geometry(&side_by_side(), (900, 300), W).unwrap();
        assert_eq!(g.buttons.len(), 2);
        for (i, r) in &g.buttons {
            assert_eq!(
                g.hit((r.left + r.right) / 2, (r.top + r.bottom) / 2),
                Some(Hit::Display(*i))
            );
        }
        let dc = g.display_card;
        assert_eq!(g.hit(dc.left + 1, dc.top + 1), None);
        assert!(g.contains(dc.left + 1, dc.top + 1));
        assert!(!g.contains(0, 0));
    }

    #[test]
    fn hovering_a_display_button_makes_it_the_target_and_it_stays() {
        assert_eq!(next_target(0, None), 0);
        assert_eq!(next_target(0, Some(Hit::Display(1))), 1);
        assert_eq!(next_target(1, Some(Hit::Region(Region::Left))), 1);
        assert_eq!(next_target(1, None), 1);
        assert_eq!(next_target(1, Some(Hit::Display(0))), 0);
    }

    #[test]
    fn region_previews_are_the_target_inset_by_12_points() {
        let a = one();
        let expect = [
            (Region::TopLeft, win(12, 12, 936, 516)),
            (Region::TopRight, win(972, 12, 936, 516)),
            (Region::BottomLeft, win(12, 552, 936, 516)),
            (Region::BottomRight, win(972, 552, 936, 516)),
            (Region::Left, win(12, 12, 936, 1056)),
            (Region::Right, win(972, 12, 936, 1056)),
            (Region::Top, win(12, 12, 1896, 516)),
            (Region::Bottom, win(12, 552, 1896, 516)),
        ];
        for (region, rect) in expect {
            assert_eq!(
                preview_rect(&a, 0, Some(Hit::Region(region))),
                Some((0, rect)),
                "{region:?}"
            );
        }
    }

    #[test]
    fn preview_inset_scales_with_the_target_display() {
        for (dpi, d) in [(96, 12), (120, 15), (144, 18), (172, 22)] {
            let a = one_at(dpi);
            let (_, r) = preview_rect(&a, 0, Some(Hit::Region(Region::Left))).unwrap();
            assert_eq!((r.left, r.top), (d, d), "dpi {dpi}");
            assert_eq!(r.right, 960 - d);
            assert_eq!(r.bottom, 1080 - d);
        }
    }

    #[test]
    fn previews_follow_a_work_area_with_another_origin_and_negative_coordinates() {
        let mut a = vec![
            area(1, 0, 0, 1920, 1080, 96),
            area(2, -1600, -200, 1600, 900, 144),
        ];
        a[0].work = PxRect::from_size(0, 40, 1920, 1040);
        let (d, r) = preview_rect(&a, 0, Some(Hit::Region(Region::Top))).unwrap();
        assert_eq!((d, r), (0, win(12, 52, 1896, 496)));
        let (d, r) = preview_rect(&a, 1, Some(Hit::Region(Region::BottomRight))).unwrap();
        assert_eq!(d, 1);
        assert_eq!(r, win(-800 + 18, 250 + 18, 800 - 36, 450 - 36));
    }

    #[test]
    fn a_display_button_previews_its_whole_work_area() {
        let a = side_by_side();
        assert_eq!(
            preview_rect(&a, 0, Some(Hit::Display(1))),
            Some((1, win(1920 + 18, 18, 1920 - 36, 1080 - 36)))
        );
        assert_eq!(
            preview_rect(&one(), 0, Some(Hit::Display(0))),
            Some((0, win(12, 12, 1896, 1056)))
        );
        assert_eq!(preview_rect(&a, 0, None), None);
        assert_eq!(preview_rect(&a, 5, Some(Hit::Region(Region::Left))), None);
    }

    #[test]
    fn a_region_fills_that_part_of_the_target_work_area() {
        let a = side_by_side();
        let w = win(600, 400, 700, 500);
        assert_eq!(
            drop_action(&a, 0, Some(Hit::Region(Region::Left)), w),
            DropAction::Place(win(0, 0, 960, 1080))
        );
        assert_eq!(
            drop_action(&a, 1, Some(Hit::Region(Region::BottomRight)), w),
            DropAction::Place(win(2880, 540, 960, 540))
        );
        assert_eq!(
            drop_action(&a, 0, Some(Hit::Region(Region::Top)), w),
            DropAction::Place(win(0, 0, 1920, 540))
        );
        assert_eq!(
            drop_action(&a, 1, Some(Hit::Region(Region::TopLeft)), w),
            DropAction::Place(win(1920, 0, 960, 540))
        );
    }

    #[test]
    fn work_area_with_a_taskbar_cuts_the_regions() {
        let mut a = one();
        a[0].work = PxRect::from_size(0, 0, 1920, 1040);
        let r = drop_action(&a, 0, Some(Hit::Region(Region::Bottom)), win(0, 0, 10, 10));
        assert_eq!(r, DropAction::Place(win(0, 520, 1920, 520)));
    }

    #[test]
    fn drop_outside_the_panel_leaves_the_window() {
        assert_eq!(
            drop_action(&side_by_side(), 0, None, win(600, 400, 700, 500)),
            DropAction::Stay
        );
    }

    #[test]
    fn a_display_button_drop_moves_the_window_there_and_maximizes_it() {
        let a = side_by_side();
        let w = win(480, 270, 960, 540);
        let DropAction::Maximize { restore, display } =
            drop_action(&a, 0, Some(Hit::Display(1)), w)
        else {
            panic!("expected a maximize");
        };
        assert_eq!(display, a[1].work);
        // The restored rect lands on the target display with the size kept by the DPI ratio.
        assert_eq!((restore.width(), restore.height()), (1440, 810));
        assert_eq!((restore.left, restore.top), (1920 + 480, 270));
        assert!(inside(restore, a[1].work));
    }

    #[test]
    fn the_one_display_button_maximizes_on_the_same_display() {
        let a = one();
        let w = win(300, 200, 500, 400);
        assert_eq!(
            drop_action(&a, 0, Some(Hit::Display(0)), w),
            DropAction::Maximize {
                restore: w,
                display: a[0].work
            }
        );
    }

    #[test]
    fn a_window_larger_than_the_target_work_area_is_shrunk_before_maximizing() {
        let a = [
            area(1, 0, 0, 2560, 1440, 96),
            area(2, 2560, 0, 1280, 720, 96),
        ];
        let r = move_to_display(win(100, 100, 2400, 1300), &a[0], &a[1]);
        assert_eq!(r, a[1].work);
        let r = move_to_display(win(2000, 100, 2400, 400), &a[0], &a[1]);
        assert_eq!(r.width(), 1280);
        assert_eq!(r.height(), 400);
        assert!(inside(r, a[1].work));
    }

    #[test]
    fn a_window_partly_off_screen_comes_back_inside_the_target() {
        let a = side_by_side();
        let r = move_to_display(win(-200, -100, 800, 600), &a[0], &a[1]);
        assert!(inside(r, a[1].work), "{r:?}");
        let r = move_to_display(win(1800, 1000, 800, 600), &a[0], &a[1]);
        assert!(inside(r, a[1].work), "{r:?}");
    }

    #[test]
    fn moves_between_displays_with_negative_origin_keep_relative_position() {
        let a = [
            area(1, 0, 0, 1920, 1080, 96),
            area(2, -1920, -1080, 1920, 1080, 96),
        ];
        let r = move_to_display(win(960, 540, 400, 300), &a[0], &a[1]);
        assert_eq!((r.left, r.top), (-960, -540));
        assert_eq!((r.width(), r.height()), (400, 300));
    }

    #[test]
    fn badge_sits_in_the_lower_left_of_the_work_area_scaled_by_dpi() {
        let mut a = area(2, 1920, 0, 1920, 1080, 144);
        a.work = PxRect::from_size(1920, 0, 1920, 1040);
        let b = badge_rect(&a);
        assert_eq!(b.left, 1920 + 32);
        assert_eq!(b.bottom, 1040 - 32);
        assert_eq!((b.width(), b.height()), (152, 117));
        let plain = badge_rect(&area(1, 0, 0, 1920, 1080, 96));
        assert_eq!((plain.left, plain.bottom), (21, 1080 - 21));
        assert_eq!((plain.width(), plain.height()), (101, 78));
    }

    #[test]
    fn no_displays_no_panel() {
        assert!(panel_geometry(&[], (0, 0), win(0, 0, 10, 10)).is_none());
        assert_eq!(
            drop_action(&[], 0, Some(Hit::Display(0)), win(0, 0, 10, 10)),
            DropAction::Stay
        );
        assert_eq!(preview_rect(&[], 0, Some(Hit::Display(0))), None);
    }
}
