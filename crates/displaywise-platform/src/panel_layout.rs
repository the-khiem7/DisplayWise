//! Quick panel content, layout, hit testing and docking. No OS calls.
//!
//! The mouse and the touch path of the panel window both end in [`hit`], so
//! one pure function decides what a press means.

use crate::geometry::{logical_to_physical, PxRect};
use crate::projection::ProjectionMode;

/// Smallest touch target edge at 100 percent scale, in pixels.
pub const MIN_TARGET_PX: i32 = 48;
/// Width of the panel at 100 percent scale.
pub const PANEL_WIDTH: i32 = 360;
const MARGIN: i32 = 12;
const GAP: i32 = 8;
const BUTTON_HEIGHT: i32 = MIN_TARGET_PX;
const HEADING_HEIGHT: i32 = 24;
const STATUS_HEIGHT: i32 = 44;

/// Something on the panel that can be pressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PanelItem {
    ShowDesktop,
    Mic,
    Screenshot,
    Record,
    /// Lock the cursor to its display, or release it.
    CursorLock,
    Projection(ProjectionMode),
    /// An app group, by its id.
    Group(u64),
}

/// How a button is drawn and whether it reacts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemState {
    Normal,
    /// Highlighted, for example the muted microphone.
    Active,
    /// Visible but not pressable.
    Disabled,
}

/// One button.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemView {
    pub item: PanelItem,
    pub label: String,
    pub state: ItemState,
}

/// One line of the panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    /// A small caption.
    Heading(String),
    /// Buttons sharing the width equally.
    Buttons(Vec<ItemView>),
}

/// Everything the panel window draws.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PanelView {
    pub rows: Vec<Row>,
    /// Message line at the bottom; may be empty.
    pub status: String,
    /// True when the status line reports a failure.
    pub status_is_error: bool,
}

/// A button with its place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    /// Rectangle relative to the top left corner of the panel.
    pub rect: PxRect,
    pub view: ItemView,
}

/// The placed panel, in physical pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    pub width: i32,
    pub height: i32,
    pub cells: Vec<Cell>,
    pub headings: Vec<(PxRect, String)>,
    pub status: PxRect,
}

/// Places the rows of `view` for a display of the given DPI.
pub fn layout(view: &PanelView, dpi: u32) -> Layout {
    let px = |v: i32| logical_to_physical(v as f32, dpi);
    // a touch target never drops under MIN_TARGET_PX scaled
    let button_h = px(BUTTON_HEIGHT).max(px(MIN_TARGET_PX));
    let (width, margin, gap) = (px(PANEL_WIDTH), px(MARGIN), px(GAP));
    let inner = width - 2 * margin;
    let mut y = margin;
    let mut cells = Vec::new();
    let mut headings = Vec::new();
    for row in &view.rows {
        match row {
            Row::Heading(text) => {
                let h = px(HEADING_HEIGHT);
                headings.push((
                    PxRect {
                        left: margin,
                        top: y,
                        right: margin + inner,
                        bottom: y + h,
                    },
                    text.clone(),
                ));
                y += h;
            }
            Row::Buttons(items) => {
                let n = items.len() as i32;
                if n > 0 {
                    let usable = inner - gap * (n - 1);
                    for (i, item) in items.iter().enumerate() {
                        let i = i as i32;
                        let left = margin + usable * i / n + gap * i;
                        let right = margin + usable * (i + 1) / n + gap * i;
                        cells.push(Cell {
                            rect: PxRect {
                                left,
                                top: y,
                                right,
                                bottom: y + button_h,
                            },
                            view: item.clone(),
                        });
                    }
                    y += button_h + gap;
                }
            }
        }
    }
    let status_h = px(STATUS_HEIGHT);
    let status = PxRect {
        left: margin,
        top: y,
        right: margin + inner,
        bottom: y + status_h,
    };
    Layout {
        width,
        height: status.bottom + margin,
        cells,
        headings,
        status,
    }
}

/// The pressable button under a point of the panel, if any.
pub fn hit(layout: &Layout, x: i32, y: i32) -> Option<PanelItem> {
    layout
        .cells
        .iter()
        .find(|c| c.view.state != ItemState::Disabled && c.rect.contains(x, y))
        .map(|c| c.view.item)
}

/// Where the panel goes on a display: the bottom right corner of the work
/// area, kept inside it. A panel larger than the work area is cut at the
/// work area edges.
pub fn dock_rect(work: PxRect, size: (i32, i32), margin: i32) -> PxRect {
    let left = (work.right - size.0 - margin).max(work.left);
    let top = (work.bottom - size.1 - margin).max(work.top);
    PxRect {
        left,
        top,
        right: (left + size.0).min(work.right),
        bottom: (top + size.1).min(work.bottom),
    }
}

/// The gap between the panel and the work area edge at the given DPI.
pub fn dock_margin(dpi: u32) -> i32 {
    logical_to_physical(MARGIN as f32, dpi)
}

/// Text size of a button label at 100 percent scale, in points.
pub const LABEL_PT: i32 = 15;
/// Smallest text size a label may shrink to so that it fits, in points.
pub const LABEL_MIN_PT: i32 = 11;

/// How a button label is drawn so that it is not cut.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LabelFit {
    /// One line at this pixel height.
    Line(i32),
    /// Two lines (split at a space) at this pixel height.
    TwoLines(String, String, i32),
}

/// Chooses how a label fits in `avail` pixels, with `width_at(text, px)` the
/// width of a text at a pixel height. In order: one line at the base size;
/// two lines at the base size when the label has a space; one line shrunk
/// towards `min_px`; two lines shrunk. When nothing fits, the smallest try is
/// returned and the end of the text is cut by the caller.
pub fn fit_label(
    text: &str,
    base_px: i32,
    min_px: i32,
    avail: i32,
    width_at: impl Fn(&str, i32) -> i32,
) -> LabelFit {
    let min_px = min_px.min(base_px);
    // The split at a space that makes the longer line shortest.
    let split = text
        .match_indices(' ')
        .map(|(i, _)| (text[..i].to_owned(), text[i + 1..].to_owned()))
        .min_by_key(|(a, b)| width_at(a, base_px).max(width_at(b, base_px)));
    let two_fit = |px: i32| {
        split
            .as_ref()
            .filter(|(a, b)| width_at(a, px) <= avail && width_at(b, px) <= avail)
            .map(|(a, b)| LabelFit::TwoLines(a.clone(), b.clone(), px))
    };
    if width_at(text, base_px) <= avail {
        return LabelFit::Line(base_px);
    }
    if let Some(fit) = two_fit(base_px) {
        return fit;
    }
    for px in (min_px..base_px).rev() {
        if width_at(text, px) <= avail {
            return LabelFit::Line(px);
        }
    }
    for px in (min_px..base_px).rev() {
        if let Some(fit) = two_fit(px) {
            return fit;
        }
    }
    LabelFit::Line(min_px)
}
#[cfg(test)]
mod tests {
    use super::*;

    fn button(item: PanelItem, state: ItemState) -> ItemView {
        ItemView {
            item,
            label: "x".into(),
            state,
        }
    }

    fn sample() -> PanelView {
        PanelView {
            rows: vec![
                Row::Buttons(vec![
                    button(PanelItem::ShowDesktop, ItemState::Normal),
                    button(PanelItem::Mic, ItemState::Active),
                ]),
                Row::Heading("Projection".into()),
                Row::Buttons(
                    ProjectionMode::ALL
                        .iter()
                        .map(|m| button(PanelItem::Projection(*m), ItemState::Normal))
                        .collect(),
                ),
                Row::Buttons(vec![button(PanelItem::Group(7), ItemState::Disabled)]),
            ],
            status: String::new(),
            status_is_error: false,
        }
    }

    #[test]
    fn every_target_is_at_least_48_scaled() {
        for dpi in [96, 110, 120, 144, 192, 288] {
            let l = layout(&sample(), dpi);
            let min = logical_to_physical(MIN_TARGET_PX as f32, dpi);
            for c in &l.cells {
                assert!(
                    c.rect.height() >= min,
                    "dpi {dpi}: height {}",
                    c.rect.height()
                );
                assert!(c.rect.width() >= min, "dpi {dpi}: width {}", c.rect.width());
            }
        }
        let l = layout(&sample(), 96);
        assert!(l.cells.iter().all(|c| c.rect.height() == 48));
    }

    #[test]
    fn cells_fill_the_row_without_overlap_and_stay_inside() {
        for dpi in [96, 110, 144, 192] {
            let l = layout(&sample(), dpi);
            let bounds = PxRect::from_size(0, 0, l.width as u32, l.height as u32);
            for (i, a) in l.cells.iter().enumerate() {
                assert!(a.rect.left >= 0 && a.rect.right <= bounds.right);
                assert!(a.rect.bottom <= l.status.top);
                for b in &l.cells[i + 1..] {
                    let overlap = a.rect.left < b.rect.right
                        && b.rect.left < a.rect.right
                        && a.rect.top < b.rect.bottom
                        && b.rect.top < a.rect.bottom;
                    assert!(!overlap, "dpi {dpi}: {:?} overlaps {:?}", a.rect, b.rect);
                }
            }
            assert!(l.status.bottom <= l.height);
        }
    }

    #[test]
    fn layout_scales_with_dpi() {
        let one = layout(&sample(), 96);
        let one_half = layout(&sample(), 144);
        assert_eq!(one.width, 360);
        assert_eq!(one_half.width, 540);
        assert!(one_half.height > one.height);
    }

    #[test]
    fn four_projection_buttons_share_a_row() {
        let l = layout(&sample(), 96);
        let row: Vec<_> = l
            .cells
            .iter()
            .filter(|c| matches!(c.view.item, PanelItem::Projection(_)))
            .collect();
        assert_eq!(row.len(), 4);
        assert!(row.iter().all(|c| c.rect.top == row[0].rect.top));
        assert!(row.windows(2).all(|w| w[0].rect.right < w[1].rect.left));
    }

    #[test]
    fn hit_finds_buttons_and_skips_disabled_ones() {
        let l = layout(&sample(), 96);
        let center = |item| {
            let c = l.cells.iter().find(|c| c.view.item == item).unwrap();
            (
                (c.rect.left + c.rect.right) / 2,
                (c.rect.top + c.rect.bottom) / 2,
            )
        };
        let (x, y) = center(PanelItem::Mic);
        assert_eq!(hit(&l, x, y), Some(PanelItem::Mic));
        let (x, y) = center(PanelItem::Projection(ProjectionMode::Extend));
        assert_eq!(
            hit(&l, x, y),
            Some(PanelItem::Projection(ProjectionMode::Extend))
        );
        let (x, y) = center(PanelItem::Group(7));
        assert_eq!(hit(&l, x, y), None, "disabled");
        assert_eq!(hit(&l, 0, 0), None, "margin");
        assert_eq!(hit(&l, -5, 10), None);
    }

    #[test]
    fn empty_view_still_has_a_status_line() {
        let l = layout(&PanelView::default(), 96);
        assert!(l.cells.is_empty() && l.height > l.status.height());
    }

    #[test]
    fn dock_sits_in_the_bottom_right_of_the_work_area() {
        let work = PxRect::from_size(0, 0, 1920, 1040);
        let r = dock_rect(work, (360, 400), 12);
        assert_eq!((r.right, r.bottom), (1920 - 12, 1040 - 12));
        assert_eq!((r.width(), r.height()), (360, 400));
    }

    #[test]
    fn dock_handles_negative_coordinates() {
        // a display left of and above the primary one
        let work = PxRect::from_size(-2560, -300, 2560, 1400);
        let r = dock_rect(work, (360, 400), 12);
        assert_eq!((r.right, r.bottom), (-12, 1100 - 12));
        assert!(r.left >= work.left && r.top >= work.top);
    }

    #[test]
    fn dock_uses_the_scale_of_its_own_display() {
        // mixed scale: the same view is larger on the 150 percent display
        let low = layout(&sample(), 96);
        let high = layout(&sample(), 144);
        let a = dock_rect(
            PxRect::from_size(0, 0, 1920, 1080),
            (low.width, low.height),
            dock_margin(96),
        );
        let b = dock_rect(
            PxRect::from_size(1920, 0, 2560, 1400),
            (high.width, high.height),
            dock_margin(144),
        );
        assert_eq!(a.width(), 360);
        assert_eq!(b.width(), 540);
        assert_eq!(b.right, 1920 + 2560 - 18);
        assert_eq!(dock_margin(144), 18);
    }

    #[test]
    fn dock_clips_a_panel_larger_than_the_work_area() {
        let work = PxRect::from_size(100, 50, 300, 200);
        let r = dock_rect(work, (360, 400), 12);
        assert_eq!((r.left, r.top, r.right, r.bottom), (100, 50, 400, 250));
    }

    #[test]
    fn a_label_stays_on_one_line_wraps_at_a_space_or_shrinks() {
        // A text 4 pixels wide per character per 10 pixels of height.
        let w = |t: &str, px: i32| t.chars().count() as i32 * px * 4 / 10;
        // 6 chars at 15 px = 36: fits.
        assert_eq!(fit_label("Extend", 15, 11, 40, w), LabelFit::Line(15));
        // 11 chars = 66 > 40; split "Second" / "only" = 36 / 24: two lines.
        assert_eq!(
            fit_label("Second only", 15, 11, 40, w),
            LabelFit::TwoLines("Second".into(), "only".into(), 15)
        );
        // No space: 9 chars at 15 = 54 > 40, at 11 = 39: shrinks.
        assert_eq!(fit_label("Duplicate", 15, 11, 40, w), LabelFit::Line(11));
        // Too long for anything: the smallest single line, cut by the caller.
        assert_eq!(
            fit_label("Duplicateeeeeee", 15, 11, 40, w),
            LabelFit::Line(11)
        );
        // Two long words shrink together.
        assert_eq!(
            fit_label("Abcdefgh ijklmnop", 15, 11, 40, w),
            LabelFit::TwoLines("Abcdefgh".into(), "ijklmnop".into(), 12)
        );
    }
}
