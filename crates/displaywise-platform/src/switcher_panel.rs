//! Pure model of the window switcher panel: where the panel sits next to the
//! dragged window, which layout region or display button a point hits, which
//! display is the target, and where a dropped window goes. No OS calls.
//!
//! All rectangles are physical pixels in virtual desktop coordinates, so the
//! model is right on displays with different scale and on displays placed left
//! of or above the primary one (negative coordinates).
//!
//! The panel has up to two cards. The upper one holds a button per display and
//! exists only with two or more displays. The lower one holds three layout boxes
//! drawn as small screens: four quarters, left and right halves, top and bottom
//! halves. Together they offer eight drop regions.

use crate::geometry::{logical_to_physical, PxRect, BASE_DPI};

/// Width of a layout box in logical points.
pub const BOX_W: f32 = 64.0;
/// Height of a layout box in logical points.
pub const BOX_H: f32 = 40.0;
/// Gap between layout boxes and between display buttons.
pub const GAP: f32 = 8.0;
/// Horizontal padding inside the layout card.
pub const LAYOUT_PAD_X: f32 = 8.0;
/// Vertical padding inside the layout card.
pub const LAYOUT_PAD_Y: f32 = 11.0;
/// Width of a display button.
pub const BUTTON_W: f32 = 68.0;
/// Height of a display button.
pub const BUTTON_H: f32 = 40.0;
/// Padding inside the display card.
pub const DISPLAY_PAD: f32 = 8.0;
/// Height of the short stem between the two cards.
pub const STEM_H: f32 = 8.0;
/// Width of the stem.
pub const STEM_W: f32 = 4.0;
/// How far the layout card reaches below the top edge of the window.
pub const OVERLAP: f32 = 6.0;
/// Smallest distance between the top of the panel and the top of the work area.
pub const TOP_MARGIN: f32 = 16.0;
/// Distance of a number badge from the lower left corner of its work area.
pub const BADGE_MARGIN: f32 = 16.0;
/// Width of a number badge.
pub const BADGE_W: f32 = 78.0;
/// Height of a number badge.
pub const BADGE_H: f32 = 60.0;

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
    /// Index of the display that holds the dragged window.
    pub holder: usize,
    /// DPI the panel is scaled with (the DPI of the holding display).
    pub dpi: u32,
    /// Smallest rectangle around both cards, without shadow.
    pub bounds: PxRect,
    /// Card with the display buttons, when there are two or more displays.
    pub display_card: Option<PxRect>,
    /// Button of each display (index in the display list), left to right.
    pub buttons: Vec<(usize, PxRect)>,
    /// Stem between the cards.
    pub stem: Option<PxRect>,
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
    let (cx, cy) = (
        (window.left + window.right) as i64 / 2,
        (window.top + window.bottom) as i64 / 2,
    );
    areas
        .iter()
        .enumerate()
        .min_by_key(|(_, a)| {
            let dx = (cx - ((a.monitor.left + a.monitor.right) as i64 / 2)).abs();
            let dy = (cy - ((a.monitor.top + a.monitor.bottom) as i64 / 2)).abs();
            dx * dx + dy * dy
        })
        .map(|(i, _)| i)
}

/// Builds the panel for a dragged window. The panel is attached to the top edge
/// of the window and centred on it: the layout card overlaps the window top by
/// a few points, the display card sits above it with a short stem between. The
/// result is moved down when there is no room above and shifted sideways when it
/// would leave the work area of the holding display. `window` is the visible
/// frame of the window at the time the drag starts.
pub fn panel_geometry(areas: &[DisplayArea], window: PxRect) -> Option<PanelGeometry> {
    let holder = holding_display(areas, window)?;
    let dpi = areas[holder].dpi;
    let work = areas[holder].work;
    let n = areas.len();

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
    let display_w = n as i32 * btn_w + (n as i32 - 1).max(0) * gap + 2 * dpad;
    let display_h = btn_h + 2 * dpad;
    let stem_h = px(STEM_H, dpi);

    let cx = (window.left + window.right) / 2;
    let layout_top = window.top - px(OVERLAP, dpi);
    let with_display = n >= 2;

    let mut layout_card = PxRect::from_size(
        cx - layout_w / 2,
        layout_top,
        layout_w as u32,
        layout_h as u32,
    );
    let mut display_card = with_display.then(|| {
        PxRect::from_size(
            cx - display_w / 2,
            layout_top - stem_h - display_h,
            display_w as u32,
            display_h as u32,
        )
    });

    let union = |a: PxRect, b: Option<PxRect>| match b {
        Some(b) => PxRect {
            left: a.left.min(b.left),
            top: a.top.min(b.top),
            right: a.right.max(b.right),
            bottom: a.bottom.max(b.bottom),
        },
        None => a,
    };
    let bounds = union(layout_card, display_card);

    // Horizontal: keep inside the work area; when wider than it, align left.
    let mut dx = 0;
    if bounds.right > work.right {
        dx = work.right - bounds.right;
    }
    if bounds.left + dx < work.left {
        dx = work.left - bounds.left;
    }
    // Vertical: push down when there is no room above, keeping a margin to the top of the work area;
    // pull up only if the panel would leave the bottom and still fit.
    let min_top = work.top + px(TOP_MARGIN, dpi);
    let mut dy = 0;
    if bounds.top < min_top {
        dy = min_top - bounds.top;
    }
    if bounds.bottom + dy > work.bottom {
        dy = (work.bottom - bounds.bottom).max(work.top - bounds.top);
    }
    let shift = |r: PxRect| PxRect {
        left: r.left + dx,
        top: r.top + dy,
        right: r.right + dx,
        bottom: r.bottom + dy,
    };
    layout_card = shift(layout_card);
    display_card = display_card.map(shift);
    let bounds = shift(bounds);

    let boxes = [0, 1, 2].map(|i| {
        PxRect::from_size(
            layout_card.left + pad_x + i * (box_w + gap),
            layout_card.top + pad_y,
            box_w as u32,
            box_h as u32,
        )
    });
    let buttons = match display_card {
        Some(card) => (0..n)
            .map(|i| {
                (
                    i,
                    PxRect::from_size(
                        card.left + dpad + i as i32 * (btn_w + gap),
                        card.top + dpad,
                        btn_w as u32,
                        btn_h as u32,
                    ),
                )
            })
            .collect(),
        None => Vec::new(),
    };
    let stem = display_card.map(|card| {
        let sw = px(STEM_W, dpi).max(1);
        PxRect::from_size(
            layout_card.left + layout_w / 2 - sw / 2,
            card.bottom,
            sw as u32,
            (layout_card.top - card.bottom).max(0) as u32,
        )
    });

    Some(PanelGeometry {
        holder,
        dpi,
        bounds,
        display_card,
        buttons,
        stem,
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
        self.layout_card.contains(x, y) || self.display_card.is_some_and(|c| c.contains(x, y))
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

/// Rectangle (the visible frame) a window gets when moved to another display:
/// the same size as seen by the user (scaled by the ratio of the two display
/// DPI values), shrunk to fit the work area, with the same relative position,
/// and kept inside the work area. The window is never maximized.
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
}

/// Decides a drop. A layout region places the window in that layout on the
/// target display; a display button moves it there; anything else leaves it.
/// `window` is the visible frame at the drop.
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
                (Some(from), Some(to)) => DropAction::Place(move_to_display(window, from, to)),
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

/// Scale in percent as a plain ratio, for drawing code that works in logical points.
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
    fn layout_boxes_meet_the_minimum_size() {
        let g = panel_geometry(&one(), win(600, 400, 700, 500)).unwrap();
        for b in g.boxes {
            assert!(b.width() >= 56 && b.height() >= 40, "{b:?}");
        }
        let g = panel_geometry(&side_by_side(), win(600, 400, 700, 500)).unwrap();
        for (_, b) in &g.buttons {
            assert!(b.width() >= 56 && b.height() >= 40, "{b:?}");
        }
    }

    #[test]
    fn one_display_has_only_the_layout_row() {
        let g = panel_geometry(&one(), win(600, 400, 700, 500)).unwrap();
        assert!(g.display_card.is_none() && g.stem.is_none() && g.buttons.is_empty());
        assert_eq!(g.bounds, g.layout_card);
        assert_eq!(g.holder, 0);
    }

    #[test]
    fn clone_mode_is_one_display() {
        // Duplicated displays are listed once by the system.
        let g = panel_geometry(&one(), win(100, 100, 400, 300)).unwrap();
        assert!(g.buttons.is_empty());
    }

    #[test]
    fn panel_is_attached_to_the_top_edge_and_centred() {
        let w = win(600, 400, 700, 500);
        let g = panel_geometry(&one(), w).unwrap();
        assert_eq!(g.layout_card.top, w.top - 6);
        let cx = (w.left + w.right) / 2;
        let pc = (g.layout_card.left + g.layout_card.right) / 2;
        assert!((cx - pc).abs() <= 1);
        // The layout card reaches into the title bar, below the window top.
        assert!(g.layout_card.bottom > w.top);
    }

    #[test]
    fn two_displays_stack_buttons_stem_and_layout() {
        let w = win(600, 400, 700, 500);
        let g = panel_geometry(&side_by_side(), w).unwrap();
        let dc = g.display_card.unwrap();
        let stem = g.stem.unwrap();
        assert_eq!(g.buttons.len(), 2);
        assert_eq!(stem.top, dc.bottom);
        assert_eq!(stem.bottom, g.layout_card.top);
        assert!(dc.bottom < g.layout_card.top + 1);
        assert_eq!(g.bounds.top, dc.top);
        assert_eq!(dc.top, w.top - 70);
        for (_, b) in &g.buttons {
            assert!(inside(*b, dc));
        }
    }

    #[test]
    fn no_room_above_pushes_the_whole_panel_down() {
        let w = win(600, 0, 700, 500);
        let g = panel_geometry(&side_by_side(), w).unwrap();
        assert_eq!(g.bounds.top, 16);
        let dc = g.display_card.unwrap();
        assert_eq!(dc.top, 16);
        // Spacing between the cards is unchanged.
        assert_eq!(g.layout_card.top - dc.bottom, 8);
    }

    #[test]
    fn top_margin_is_16_points_scaled_by_the_display() {
        // 100 percent: the panel starts 16 px below the top of the work area.
        let a = one();
        let g = panel_geometry(&a, win(600, 0, 700, 500)).unwrap();
        assert_eq!(g.bounds.top - a[0].work.top, 16);
        // 150 percent: 24 px.
        let mut b = one();
        b[0].dpi = 144;
        let g = panel_geometry(&b, win(600, 0, 700, 500)).unwrap();
        assert_eq!(g.bounds.top - b[0].work.top, 24);
        // 125 percent: 20 px.
        let mut c = one();
        c[0].dpi = 120;
        let g = panel_geometry(&c, win(600, 0, 700, 500)).unwrap();
        assert_eq!(g.bounds.top - c[0].work.top, 20);
    }

    #[test]
    fn top_margin_applies_to_the_display_card_and_keeps_the_stack_together() {
        for dpi in [96, 144] {
            let mut a = side_by_side();
            a[0].dpi = dpi;
            let margin = if dpi == 96 { 16 } else { 24 };
            let g = panel_geometry(&a, win(600, 10, 700, 500)).unwrap();
            let dc = g.display_card.unwrap();
            assert_eq!(dc.top - a[0].work.top, margin, "dpi {dpi}");
            assert_eq!(g.bounds.top, dc.top);
            // The gap between the cards is the same as without the push.
            let free = panel_geometry(&a, win(600, 400, 700, 500)).unwrap();
            assert_eq!(
                g.layout_card.top - dc.bottom,
                free.layout_card.top - free.display_card.unwrap().bottom
            );
        }
    }

    #[test]
    fn a_window_with_room_above_is_not_moved_by_the_margin() {
        let a = one();
        // The layout card top would be at 20 (window top 26), which is below the margin.
        let g = panel_geometry(&a, win(600, 26, 700, 500)).unwrap();
        assert_eq!(g.layout_card.top, 20);
        // Window top 18: the card would start at 12, so it moves down to 16.
        let g = panel_geometry(&a, win(600, 18, 700, 500)).unwrap();
        assert_eq!(g.layout_card.top, 16);
    }

    #[test]
    fn the_margin_is_measured_from_a_work_area_that_does_not_start_at_zero() {
        let mut a = one();
        a[0].work = PxRect::from_size(0, 48, 1920, 1032);
        let g = panel_geometry(&a, win(600, 48, 700, 500)).unwrap();
        assert_eq!(g.bounds.top, 48 + 16);
    }
    #[test]
    fn panel_shifts_inside_at_each_horizontal_edge() {
        let work = one()[0].work;
        let left = panel_geometry(&one(), win(-300, 300, 700, 400)).unwrap();
        assert_eq!(left.bounds.left, work.left);
        let right = panel_geometry(&one(), win(1700, 300, 700, 400)).unwrap();
        assert_eq!(right.bounds.right, work.right);
        assert!(inside(right.bounds, work));
    }

    #[test]
    fn panel_stays_inside_near_the_bottom_edge() {
        let work = one()[0].work;
        let g = panel_geometry(&one(), win(500, 1060, 700, 400)).unwrap();
        assert!(inside(g.bounds, work), "{:?}", g.bounds);
    }

    #[test]
    fn window_partly_off_screen_uses_the_display_it_overlaps_most() {
        let a = side_by_side();
        // Mostly on display 2, partly on display 1.
        let w = win(1700, 300, 800, 500);
        let g = panel_geometry(&a, w).unwrap();
        assert_eq!(g.holder, 1);
        assert_eq!(g.dpi, 144);
        assert!(inside(g.bounds, a[1].work));
        // Mostly on display 1.
        let g = panel_geometry(&a, win(1100, 300, 900, 500)).unwrap();
        assert_eq!(g.holder, 0);
        assert!(inside(g.bounds, a[0].work));
    }

    #[test]
    fn window_on_no_display_uses_the_nearest() {
        let a = side_by_side();
        let g = panel_geometry(&a, win(9000, 300, 300, 200)).unwrap();
        assert_eq!(g.holder, 1);
        let g = panel_geometry(&a, win(-3000, 300, 300, 200)).unwrap();
        assert_eq!(g.holder, 0);
    }

    #[test]
    fn display_left_of_and_above_the_primary_use_negative_coordinates() {
        let a = [
            area(1, 0, 0, 1920, 1080, 96),
            area(2, -1600, 0, 1600, 900, 96),
            area(3, 0, -1080, 1920, 1080, 96),
        ];
        let g = panel_geometry(&a, win(-1200, 200, 700, 400)).unwrap();
        assert_eq!(g.holder, 1);
        assert!(inside(g.bounds, a[1].work));
        assert_eq!(g.buttons.len(), 3);
        // A window at the top of the display above the primary: pushed down inside it.
        let g = panel_geometry(&a, win(500, -1080, 700, 400)).unwrap();
        assert_eq!(g.holder, 2);
        assert_eq!(g.bounds.top, -1080 + 16);
        assert!(inside(g.bounds, a[2].work));
    }

    #[test]
    fn mixed_scale_sizes_the_panel_by_the_holding_display() {
        let a = side_by_side();
        let g1 = panel_geometry(&a, win(600, 400, 700, 500)).unwrap();
        let g2 = panel_geometry(&a, win(2600, 400, 700, 500)).unwrap();
        assert_eq!((g1.holder, g2.holder), (0, 1));
        assert_eq!(g1.layout_card.width(), 224);
        assert_eq!(g2.layout_card.width(), 336);
        assert_eq!(g2.boxes[0].height(), 60);
    }

    #[test]
    fn maximized_window_at_drag_start_pushes_the_panel_down_and_centres() {
        let a = one();
        let max = a[0].work;
        let g = panel_geometry(&a, max).unwrap();
        assert_eq!(g.bounds.top, max.top + 16);
        let cx = (max.left + max.right) / 2;
        let pc = (g.layout_card.left + g.layout_card.right) / 2;
        assert!((cx - pc).abs() <= 1);
        assert!(inside(g.bounds, max));
    }

    #[test]
    fn taskbar_strip_is_outside_the_work_area() {
        let mut a = one();
        a[0].work = PxRect::from_size(0, 0, 1920, 1040);
        let g = panel_geometry(&a, win(500, 900, 700, 400)).unwrap();
        assert!(inside(g.bounds, a[0].work));
    }

    #[test]
    fn eight_regions_are_hit_inside_their_boxes() {
        let g = panel_geometry(&one(), win(600, 400, 700, 500)).unwrap();
        for region in Region::ALL {
            let cell = g.region_cell(region);
            let (cx, cy) = ((cell.left + cell.right) / 2, (cell.top + cell.bottom) / 2);
            assert_eq!(g.hit(cx, cy), Some(Hit::Region(region)), "{region:?}");
        }
        // Gaps, padding and the window below are no region.
        let gap_x = g.boxes[0].right + 2;
        assert_eq!(g.hit(gap_x, g.boxes[0].top + 5), None);
        assert_eq!(g.hit(g.layout_card.left + 1, g.layout_card.top + 1), None);
        assert_eq!(g.hit(700, 700), None);
        // Boxes are small screens: the right edge is exclusive.
        let b = g.boxes[1];
        assert_eq!(g.hit(b.right, (b.top + b.bottom) / 2), None);
    }

    #[test]
    fn display_buttons_are_hit_and_labelled_by_list_index() {
        let g = panel_geometry(&side_by_side(), win(600, 400, 700, 500)).unwrap();
        for (i, r) in &g.buttons {
            assert_eq!(
                g.hit((r.left + r.right) / 2, (r.top + r.bottom) / 2),
                Some(Hit::Display(*i))
            );
        }
        let dc = g.display_card.unwrap();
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
    fn a_region_fills_that_part_of_the_target_work_area() {
        let a = side_by_side();
        let w = win(600, 400, 700, 500);
        let on_one = drop_action(&a, 0, Some(Hit::Region(Region::Left)), w);
        assert_eq!(on_one, DropAction::Place(win(0, 0, 960, 1080)));
        let on_two = drop_action(&a, 1, Some(Hit::Region(Region::BottomRight)), w);
        assert_eq!(on_two, DropAction::Place(win(2880, 540, 960, 540)));
        let top = drop_action(&a, 0, Some(Hit::Region(Region::Top)), w);
        assert_eq!(top, DropAction::Place(win(0, 0, 1920, 540)));
        let tl = drop_action(&a, 1, Some(Hit::Region(Region::TopLeft)), w);
        assert_eq!(tl, DropAction::Place(win(1920, 0, 960, 540)));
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
    fn drop_on_a_display_button_keeps_size_and_relative_position() {
        let a = side_by_side();
        // 100 percent to 150 percent: the window keeps its look, so its pixel size grows.
        let w = win(480, 270, 960, 540);
        let moved = drop_action(&a, 0, Some(Hit::Display(1)), w);
        let DropAction::Place(r) = moved else {
            panic!("expected a placement");
        };
        assert_eq!((r.width(), r.height()), (1440, 810));
        // A quarter across the width: 25 percent of display 2 (1920 px).
        assert_eq!(r.left, 1920 + 480);
        assert_eq!(r.top, 270);
        assert!(inside(r, a[1].work));
    }

    #[test]
    fn move_back_to_a_100_percent_display_shrinks_by_the_ratio() {
        let a = side_by_side();
        let w = win(2400, 405, 1440, 810);
        let r = move_to_display(w, &a[1], &a[0]);
        assert_eq!((r.width(), r.height()), (960, 540));
        assert!(inside(r, a[0].work));
    }

    #[test]
    fn a_window_larger_than_the_target_work_area_is_shrunk_to_fit() {
        let a = [
            area(1, 0, 0, 2560, 1440, 96),
            area(2, 2560, 0, 1280, 720, 96),
        ];
        let w = win(100, 100, 2400, 1300);
        let r = move_to_display(w, &a[0], &a[1]);
        assert_eq!(r, a[1].work);
        // Also when only one side is too large.
        let r = move_to_display(win(2000, 100, 2400, 400), &a[0], &a[1]);
        assert_eq!(r.width(), 1280);
        assert_eq!(r.height(), 400);
        assert!(inside(r, a[1].work));
    }

    #[test]
    fn a_window_partly_off_screen_comes_back_inside_the_target() {
        let a = side_by_side();
        let w = win(-200, -100, 800, 600);
        let r = move_to_display(w, &a[0], &a[1]);
        assert!(inside(r, a[1].work), "{r:?}");
        let w = win(1800, 1000, 800, 600);
        let r = move_to_display(w, &a[0], &a[1]);
        assert!(inside(r, a[1].work), "{r:?}");
    }

    #[test]
    fn moves_between_displays_with_negative_origin_keep_relative_position() {
        let a = [
            area(1, 0, 0, 1920, 1080, 96),
            area(2, -1920, -1080, 1920, 1080, 96),
        ];
        let w = win(960, 540, 400, 300);
        let r = move_to_display(w, &a[0], &a[1]);
        assert_eq!((r.left, r.top), (-960, -540));
        assert_eq!((r.width(), r.height()), (400, 300));
    }

    #[test]
    fn moving_to_the_same_display_keeps_the_window() {
        let a = one();
        let w = win(300, 200, 500, 400);
        assert_eq!(move_to_display(w, &a[0], &a[0]), w);
    }

    #[test]
    fn move_uses_the_work_area_not_the_taskbar() {
        let mut a = [
            area(1, 0, 0, 1920, 1080, 96),
            area(2, 1920, 0, 1920, 1080, 96),
        ];
        a[1].work = PxRect::from_size(1920, 0, 1920, 1040);
        let r = move_to_display(win(100, 900, 400, 300), &a[0], &a[1]);
        assert!(inside(r, a[1].work));
        assert_eq!(r.bottom, 1040);
    }

    #[test]
    fn badge_sits_in_the_lower_left_of_the_work_area_scaled_by_dpi() {
        let mut a = area(2, 1920, 0, 1920, 1080, 144);
        a.work = PxRect::from_size(1920, 0, 1920, 1040);
        let b = badge_rect(&a);
        assert_eq!(b.left, 1920 + 24);
        assert_eq!(b.bottom, 1040 - 24);
        assert_eq!((b.width(), b.height()), (117, 90));
        let plain = badge_rect(&area(1, 0, 0, 1920, 1080, 96));
        assert_eq!((plain.left, plain.bottom), (16, 1080 - 16));
        assert_eq!((plain.width(), plain.height()), (78, 60));
    }

    #[test]
    fn no_displays_no_panel() {
        assert!(panel_geometry(&[], win(0, 0, 10, 10)).is_none());
        assert_eq!(
            drop_action(&[], 0, Some(Hit::Display(0)), win(0, 0, 10, 10)),
            DropAction::Stay
        );
    }
}
