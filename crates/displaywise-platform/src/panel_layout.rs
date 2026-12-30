//! Quick panel content, layout, hit testing and docking. No OS calls.
//!
//! The layout follows the picked sketch (DW-D22, direction a): a header with
//! the mark, the name and the settings button; a grid of tiles (three, then
//! two per row); the display mode segmented control; the app group list or
//! its empty state; and a status line for the last result. Every size is a
//! design token in points, scaled to the display and rounded on its own.
//!
//! The mouse, the touch and the accessibility paths of the panel window all
//! end in [`hit`] or in the cell list, so one pure function decides what a
//! press means.

use crate::geometry::{logical_to_physical, PxRect};
use crate::projection::ProjectionMode;
use crate::tokens::{size, space, typography};

/// Smallest touch target edge on the panel at 100 percent, in points
/// (`size.control-panel`).
pub const MIN_TARGET_PT: i32 = size::CONTROL_PANEL as i32;
/// Width of the panel at 100 percent (`size.panel-width`).
pub const PANEL_WIDTH: i32 = size::PANEL_WIDTH as i32;
/// Tiles in the first row of the grid; the others go two by two.
pub const FIRST_ROW_TILES: usize = 3;
/// Width of the empty state button at 100 percent, in points.
pub const EMPTY_BUTTON_WIDTH: f32 = 144.0;
/// Width of the `Edit` link target at 100 percent, in points.
pub const EDIT_LINK_WIDTH: f32 = 48.0;
/// Height of the `Edit` link target at 100 percent, in points.
pub const EDIT_LINK_HEIGHT: f32 = 32.0;

/// The settings page a panel control opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SettingsPage {
    QuickPanel,
    AppGroups,
}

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
    /// Opens the settings window at a page: the header button, the `Edit`
    /// link and the empty state button.
    Settings(SettingsPage),
}

/// The state of a control as the view sets it. Hover, pressed and focus
/// come from the window, not from the view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ItemState {
    /// Off, or an action at rest.
    #[default]
    Normal,
    /// On: the accent fill (microphone live, cursor locked).
    Active,
    /// Visible but not pressable.
    Disabled,
    /// Working: a progress ring, not pressable.
    Busy,
    /// No device or turned off: the disabled look and a caption with the
    /// reason, not pressable.
    Unavailable,
}

impl ItemState {
    /// True when a press does something.
    pub fn pressable(self) -> bool {
        matches!(self, ItemState::Normal | ItemState::Active)
    }
}

/// One tile of the grid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TileView {
    pub item: PanelItem,
    pub label: String,
    /// State caption at the top right (`On`, `Muted`, `Off`); may be empty.
    pub caption: String,
    /// Icon file name (see [`crate::icons`]).
    pub icon: &'static str,
    pub state: ItemState,
    /// True for an on/off tile (a toggle button for screen readers).
    pub toggle: bool,
}

/// One row of the app group list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupRow {
    pub id: u64,
    pub name: String,
    /// Small text at the right, for example the launch progress.
    pub caption: String,
    pub state: ItemState,
}

/// What the status line shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StatusKind {
    #[default]
    Info,
    /// Something is running: a progress ring.
    Busy,
    Error,
}

/// Everything the panel window draws.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PanelView {
    pub tiles: Vec<TileView>,
    /// The display mode in use, read with a query; `None` when unknown, and
    /// then no segment is selected.
    pub mode: Option<ProjectionMode>,
    /// True with one display: only `PC only` can work, the other display
    /// modes show disabled.
    pub single_display: bool,
    /// Caption above the group list.
    pub groups_label: String,
    pub groups: Vec<GroupRow>,
    /// Message line at the bottom; empty hides it.
    pub status: String,
    pub status_kind: StatusKind,
}

/// What a cell is, for drawing and for the accessibility tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellKind {
    /// The settings button of the header.
    Settings,
    /// A tile, by its index in [`PanelView::tiles`].
    Tile(usize),
    /// A display mode segment, by its index in [`ProjectionMode::ALL`].
    Segment(usize),
    /// The `Edit` link next to the group caption.
    EditLink,
    /// A group row, by its index in [`PanelView::groups`].
    Group(usize),
    /// The button of the empty group state.
    EmptyAction,
}

/// A pressable place of the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    /// Rectangle relative to the top left corner of the panel body.
    pub rect: PxRect,
    pub item: PanelItem,
    pub kind: CellKind,
    pub state: ItemState,
}

/// The placed panel, in physical pixels relative to the panel body (the
/// rounded card; its shadow lies outside, see [`surface_margin`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    pub dpi: u32,
    pub width: i32,
    pub height: i32,
    pub header: PxRect,
    pub mark: PxRect,
    pub title: PxRect,
    /// Every pressable cell in reading order, which is the Tab order.
    pub cells: Vec<Cell>,
    pub mode_label: PxRect,
    /// The frame of the segmented control.
    pub segmented: PxRect,
    pub groups_label: PxRect,
    /// The empty state card when there are no groups.
    pub empty: Option<PxRect>,
    /// The status line, the full body width, when there is a message.
    pub status: Option<PxRect>,
}

impl Layout {
    /// The cell of an item.
    pub fn cell(&self, item: PanelItem) -> Option<&Cell> {
        self.cells.iter().find(|c| c.item == item)
    }

    /// The body rectangle (origin at 0, 0).
    pub fn body(&self) -> PxRect {
        PxRect::from_size(0, 0, self.width as u32, self.height as u32)
    }
}

/// Points to pixels at a DPI, rounded on its own.
pub fn px(points: f32, dpi: u32) -> i32 {
    logical_to_physical(points, dpi)
}

/// Height of the segmented control at 100 percent, in points: stroke, the
/// `space.2xs` inset, `space.sm` padding, the large icon, `space.2xs` and a
/// caption line.
pub fn segmented_height_pt() -> f32 {
    2.0 * size::STROKE
        + 2.0 * space::XXS
        + 2.0 * space::SM
        + size::ICON_LG
        + space::XXS
        + typography::CAPTION.line
}

/// Height of the empty state card at 100 percent, in points.
pub fn empty_height_pt() -> f32 {
    space::XL
        + size::ICON_XL
        + space::XS
        + space::SM
        + typography::BODY_STRONG.line
        + space::XS
        + typography::CAPTION.line
        + space::XS
        + space::MD
        + size::CONTROL_PANEL
        + space::XL
}

/// Places the panel content of `view` for a display of the given DPI.
pub fn layout(view: &PanelView, dpi: u32) -> Layout {
    let p = |v: f32| px(v, dpi);
    let width = p(size::PANEL_WIDTH);
    let pad = p(space::MD);
    let inner = width - 2 * pad;
    let mut cells = Vec::new();

    // Header: mark, name, settings button.
    let header_h = p(size::CONTROL_PANEL);
    let header = PxRect {
        left: pad,
        top: pad,
        right: width - pad,
        bottom: pad + header_h,
    };
    let mark_size = p(size::ICON_LG);
    let mark_left = header.left + p(space::XS);
    let mark_top = header.top + (header_h - mark_size) / 2;
    let mark = PxRect::from_size(mark_left, mark_top, mark_size as u32, mark_size as u32);
    let settings = PxRect {
        left: header.right - header_h,
        top: header.top,
        right: header.right,
        bottom: header.bottom,
    };
    let title = PxRect {
        left: mark.right + p(space::SM),
        top: header.top,
        right: settings.left - p(space::SM),
        bottom: header.bottom,
    };
    cells.push(Cell {
        rect: settings,
        item: PanelItem::Settings(SettingsPage::QuickPanel),
        kind: CellKind::Settings,
        state: ItemState::Normal,
    });
    let mut y = header.bottom + pad;

    // Tile grid.
    let gap = p(space::SM);
    let tile_h = p(size::TILE);
    let mut index = 0;
    while index < view.tiles.len() {
        let n = if index == 0 {
            FIRST_ROW_TILES.min(view.tiles.len())
        } else {
            2.min(view.tiles.len() - index)
        };
        let usable = inner - gap * (n as i32 - 1);
        for i in 0..n {
            let ii = i as i32;
            let tile = &view.tiles[index + i];
            cells.push(Cell {
                rect: PxRect {
                    left: pad + usable * ii / n as i32 + gap * ii,
                    top: y,
                    right: pad + usable * (ii + 1) / n as i32 + gap * ii,
                    bottom: y + tile_h,
                },
                item: tile.item,
                kind: CellKind::Tile(index + i),
                state: tile.state,
            });
        }
        index += n;
        y += tile_h + if index < view.tiles.len() { gap } else { 0 };
    }
    if !view.tiles.is_empty() {
        y += pad;
    }

    // A caption line, then `space.sm` to what it names (the sketch pulls the
    // `space.md` gap in by `space.xs`).
    let caption_h = p(typography::CAPTION.line);
    let label_gap = p(space::SM);
    let mode_label = PxRect {
        left: pad,
        top: y,
        right: width - pad,
        bottom: y + caption_h,
    };
    y = mode_label.bottom + label_gap;

    // Segmented control.
    let segmented = PxRect {
        left: pad,
        top: y,
        right: width - pad,
        bottom: y + p(segmented_height_pt()),
    };
    let inset = p(size::STROKE) + p(space::XXS);
    let seg_gap = p(space::XXS);
    let seg_inner = segmented.width() - 2 * inset;
    let n = ProjectionMode::ALL.len() as i32;
    let usable = seg_inner - seg_gap * (n - 1);
    for (i, mode) in ProjectionMode::ALL.iter().enumerate() {
        let ii = i as i32;
        cells.push(Cell {
            rect: PxRect {
                left: segmented.left + inset + usable * ii / n + seg_gap * ii,
                top: segmented.top + inset,
                right: segmented.left + inset + usable * (ii + 1) / n + seg_gap * ii,
                bottom: segmented.bottom - inset,
            },
            item: PanelItem::Projection(*mode),
            kind: CellKind::Segment(i),
            state: if view.single_display && *mode != ProjectionMode::PcScreenOnly {
                ItemState::Disabled
            } else {
                ItemState::Normal
            },
        });
    }
    y = segmented.bottom + pad;

    // Group caption with the `Edit` link.
    let groups_label = PxRect {
        left: pad,
        top: y,
        right: width - pad,
        bottom: y + caption_h,
    };
    if !view.groups.is_empty() {
        let (lw, lh) = (p(EDIT_LINK_WIDTH), p(EDIT_LINK_HEIGHT));
        let mid = (groups_label.top + groups_label.bottom) / 2;
        cells.push(Cell {
            rect: PxRect {
                left: groups_label.right - lw,
                top: mid - lh / 2,
                right: groups_label.right,
                bottom: mid - lh / 2 + lh,
            },
            item: PanelItem::Settings(SettingsPage::AppGroups),
            kind: CellKind::EditLink,
            state: ItemState::Normal,
        });
    }
    y = groups_label.bottom + label_gap;

    // Group rows, or the empty state.
    let mut empty = None;
    if view.groups.is_empty() {
        let card = PxRect {
            left: pad,
            top: y,
            right: width - pad,
            bottom: y + p(empty_height_pt()),
        };
        let bw = p(EMPTY_BUTTON_WIDTH);
        let bh = p(size::CONTROL_PANEL);
        let bl = (card.left + card.right - bw) / 2;
        let bt = card.bottom - p(space::XL) - bh;
        cells.push(Cell {
            rect: PxRect::from_size(bl, bt, bw as u32, bh as u32),
            item: PanelItem::Settings(SettingsPage::AppGroups),
            kind: CellKind::EmptyAction,
            state: ItemState::Normal,
        });
        empty = Some(card);
        y = card.bottom;
    } else {
        let row_h = p(size::CONTROL_PANEL);
        let out = p(space::XS);
        for (i, g) in view.groups.iter().enumerate() {
            cells.push(Cell {
                rect: PxRect {
                    left: pad - out,
                    top: y,
                    right: width - pad + out,
                    bottom: y + row_h,
                },
                item: PanelItem::Group(g.id),
                kind: CellKind::Group(i),
                state: g.state,
            });
            y += row_h;
        }
    }
    y += pad;

    // Status line: the full width, down to the bottom edge.
    let status = if view.status.is_empty() {
        None
    } else {
        let r = PxRect {
            left: 0,
            top: y,
            right: width,
            bottom: y + p(size::CONTROL_PANEL),
        };
        y = r.bottom;
        Some(r)
    };

    Layout {
        dpi,
        width,
        height: y,
        header,
        mark,
        title,
        cells,
        mode_label,
        segmented,
        groups_label,
        empty,
        status,
    }
}

/// The pressable cell under a point of the panel body, if any.
pub fn hit(layout: &Layout, x: i32, y: i32) -> Option<PanelItem> {
    layout
        .cells
        .iter()
        .find(|c| c.state.pressable() && c.rect.contains(x, y))
        .map(|c| c.item)
}

/// The margin around the body that holds the `elevation.3` shadow, in pixels.
pub fn surface_margin(dpi: u32) -> i32 {
    crate::panel_render::shadow_margin(dpi)
}

/// The window rectangle (body plus shadow margin) for a body rectangle.
pub fn surface_rect(body: PxRect, dpi: u32) -> PxRect {
    let m = surface_margin(dpi);
    PxRect {
        left: body.left - m,
        top: body.top - m,
        right: body.right + m,
        bottom: body.bottom + m,
    }
}

/// Where the panel body goes on a display: the bottom right corner of the
/// work area, kept inside it. A panel larger than the work area is cut at the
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

/// A side of a display.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Left,
    Top,
    Right,
    Bottom,
}

/// The area the panel docks in. With an auto-hide taskbar Windows reports the
/// whole display as the work area, and the bar slides in over that edge when
/// the pointer reaches it, covering the panel. `bars` are the auto-hide bars
/// of the display (edge and thickness in pixels); a work area side that lies
/// on such an edge gives up the bar's thickness, as it would for a bar that
/// is always shown.
pub fn dock_area(work: PxRect, monitor: PxRect, bars: &[(Edge, i32)]) -> PxRect {
    let mut a = work;
    for &(edge, thick) in bars {
        let thick = thick.max(0);
        match edge {
            Edge::Bottom if work.bottom >= monitor.bottom => {
                a.bottom = a.bottom.min(monitor.bottom - thick)
            }
            Edge::Top if work.top <= monitor.top => a.top = a.top.max(monitor.top + thick),
            Edge::Right if work.right >= monitor.right => {
                a.right = a.right.min(monitor.right - thick)
            }
            Edge::Left if work.left <= monitor.left => a.left = a.left.max(monitor.left + thick),
            _ => {}
        }
    }
    if a.right <= a.left || a.bottom <= a.top {
        work
    } else {
        a
    }
}

/// The gap between the panel and the work area edge at the given DPI
/// (`size.panel-dock`).
pub fn dock_margin(dpi: u32) -> i32 {
    px(size::PANEL_DOCK, dpi)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub const SCALES: [u32; 5] = [96, 120, 144, 168, 192];

    pub fn tile(item: PanelItem, state: ItemState) -> TileView {
        TileView {
            item,
            label: "x".into(),
            caption: String::new(),
            icon: "mic",
            state,
            toggle: false,
        }
    }

    pub fn sample(groups: usize, status: &str) -> PanelView {
        PanelView {
            tiles: vec![
                tile(PanelItem::ShowDesktop, ItemState::Normal),
                tile(PanelItem::Screenshot, ItemState::Normal),
                tile(PanelItem::Record, ItemState::Normal),
                tile(PanelItem::Mic, ItemState::Active),
                tile(PanelItem::CursorLock, ItemState::Disabled),
            ],
            mode: Some(ProjectionMode::Extend),
            single_display: false,
            groups_label: "App groups".into(),
            groups: (0..groups)
                .map(|i| GroupRow {
                    id: 7 + i as u64,
                    name: format!("G{i}"),
                    caption: String::new(),
                    state: ItemState::Normal,
                })
                .collect(),
            status: status.into(),
            status_kind: StatusKind::Info,
        }
    }

    fn overlap(a: PxRect, b: PxRect) -> bool {
        a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
    }

    #[test]
    fn sizes_at_100_percent_are_the_tokens_of_the_sketch() {
        let l = layout(&sample(2, ""), 96);
        assert_eq!((l.width, l.height), (360, 444), "sketch: 360 by 444");
        assert_eq!(l.header, PxRect::from_size(12, 12, 336, 40));
        assert_eq!(l.mark, PxRect::from_size(16, 20, 24, 24));
        let settings = l
            .cell(PanelItem::Settings(SettingsPage::QuickPanel))
            .unwrap();
        assert_eq!(settings.rect, PxRect::from_size(308, 12, 40, 40));
        let tiles: Vec<_> = l
            .cells
            .iter()
            .filter(|c| matches!(c.kind, CellKind::Tile(_)))
            .map(|c| c.rect)
            .collect();
        assert_eq!(tiles[0], PxRect::from_size(12, 64, 106, 72));
        assert_eq!(tiles[2].right, 348);
        assert_eq!(tiles[3], PxRect::from_size(12, 144, 164, 72));
        assert_eq!(tiles[4], PxRect::from_size(184, 144, 164, 72));
        assert_eq!(l.mode_label.top, 228);
        assert_eq!(l.segmented, PxRect::from_size(12, 252, 336, 64));
        assert_eq!(l.groups_label.top, 328);
        let rows: Vec<_> = l
            .cells
            .iter()
            .filter(|c| matches!(c.kind, CellKind::Group(_)))
            .map(|c| c.rect)
            .collect();
        assert_eq!(rows[0], PxRect::from_size(8, 352, 344, 40));
        assert_eq!(rows[1].bottom, 432);
        assert!(l.status.is_none() && l.empty.is_none());
    }

    #[test]
    fn the_empty_state_and_the_status_line_add_their_heights() {
        let l = layout(&sample(0, "No microphone found"), 96);
        let card = l.empty.unwrap();
        assert_eq!(card, PxRect::from_size(12, 352, 336, 204));
        let b = l
            .cell(PanelItem::Settings(SettingsPage::AppGroups))
            .unwrap();
        assert_eq!(b.kind, CellKind::EmptyAction);
        assert_eq!((b.rect.width(), b.rect.height()), (144, 40));
        assert_eq!(b.rect.bottom, card.bottom - 24);
        let s = l.status.unwrap();
        assert_eq!(s, PxRect::from_size(0, 568, 360, 40));
        assert_eq!(l.height, 608);
        assert!(l.cells.iter().all(|c| c.kind != CellKind::EditLink));
    }

    #[test]
    fn every_target_is_at_least_the_panel_control_size() {
        for dpi in SCALES {
            for groups in [0, 3] {
                let l = layout(&sample(groups, "x"), dpi);
                let min = px(MIN_TARGET_PT as f32, dpi);
                for c in &l.cells {
                    let (w, h) = (c.rect.width(), c.rect.height());
                    match c.kind {
                        CellKind::EditLink => {
                            assert!(h >= px(EDIT_LINK_HEIGHT, dpi), "dpi {dpi} link {h}");
                        }
                        CellKind::Segment(_) => {
                            assert!(h >= min && w >= min, "dpi {dpi} segment {w}x{h}");
                        }
                        _ => assert!(h >= min && w >= min, "dpi {dpi} {:?}: {w}x{h}", c.kind),
                    }
                }
            }
        }
    }

    #[test]
    fn cells_do_not_overlap_and_stay_inside_from_100_to_200_percent() {
        for dpi in SCALES {
            for groups in [0, 1, 6] {
                let l = layout(&sample(groups, "status"), dpi);
                let body = l.body();
                for (i, a) in l.cells.iter().enumerate() {
                    assert!(
                        a.rect.left >= 0
                            && a.rect.top >= 0
                            && a.rect.right <= body.right
                            && a.rect.bottom <= body.bottom,
                        "dpi {dpi}: {:?} outside",
                        a.kind
                    );
                    for b in &l.cells[i + 1..] {
                        assert!(
                            !overlap(a.rect, b.rect),
                            "dpi {dpi}: {:?} overlaps {:?}",
                            a.kind,
                            b.kind
                        );
                    }
                    if let Some(s) = l.status {
                        assert!(a.rect.bottom <= s.top);
                    }
                }
                assert!(l.segmented.bottom < l.groups_label.top);
                assert!(l.mode_label.bottom <= l.segmented.top);
            }
        }
    }

    #[test]
    fn padding_is_even_on_every_side_at_every_scale() {
        for dpi in SCALES {
            let l = layout(&sample(2, ""), dpi);
            let pad = px(space::MD, dpi);
            assert_eq!(l.header.left, pad);
            assert_eq!(l.width - l.header.right, pad, "dpi {dpi}");
            assert_eq!(l.header.top, pad);
            let last = l.cells.last().unwrap().rect;
            // the rows reach out by space.xs on both sides
            assert_eq!(last.left, pad - px(space::XS, dpi));
            assert_eq!(l.width - last.right, last.left);
            assert_eq!(l.height - last.bottom, pad, "dpi {dpi} bottom");
            // tile rows fill the inner width exactly
            for c in l
                .cells
                .iter()
                .filter(|c| matches!(c.kind, CellKind::Tile(2 | 4)))
            {
                assert_eq!(c.rect.right, l.width - pad, "dpi {dpi}");
            }
            let segs: Vec<_> = l
                .cells
                .iter()
                .filter(|c| matches!(c.kind, CellKind::Segment(_)))
                .collect();
            let inset = px(size::STROKE, dpi) + px(space::XXS, dpi);
            assert_eq!(segs[0].rect.left - l.segmented.left, inset);
            assert_eq!(l.segmented.right - segs[3].rect.right, inset);
            let widths: Vec<_> = segs.iter().map(|c| c.rect.width()).collect();
            assert!(widths.iter().max().unwrap() - widths.iter().min().unwrap() <= 1);
        }
    }

    #[test]
    fn layout_scales_with_dpi() {
        let one = layout(&sample(2, ""), 96);
        let two = layout(&sample(2, ""), 192);
        assert_eq!(two.width, 720);
        assert_eq!(two.height, 888);
        let half = layout(&sample(2, ""), 144);
        assert_eq!(half.width, 540);
        assert!(half.height > one.height);
    }

    #[test]
    fn with_one_display_only_pc_only_can_be_pressed() {
        let mut v = sample(1, "");
        v.single_display = true;
        let l = layout(&v, 96);
        for (i, mode) in ProjectionMode::ALL.iter().enumerate() {
            let c = l.cell(PanelItem::Projection(*mode)).unwrap();
            assert_eq!(
                c.state.pressable(),
                *mode == ProjectionMode::PcScreenOnly,
                "segment {i}"
            );
        }
        let l = layout(&sample(1, ""), 96);
        assert!(ProjectionMode::ALL.iter().all(|m| l
            .cell(PanelItem::Projection(*m))
            .unwrap()
            .state
            .pressable()));
    }

    #[test]
    fn four_segments_share_the_control_in_mode_order() {
        let l = layout(&sample(0, ""), 96);
        let segs: Vec<_> = l
            .cells
            .iter()
            .filter(|c| matches!(c.item, PanelItem::Projection(_)))
            .collect();
        assert_eq!(segs.len(), 4);
        for (i, c) in segs.iter().enumerate() {
            assert_eq!(c.item, PanelItem::Projection(ProjectionMode::ALL[i]));
        }
        assert!(segs.windows(2).all(|w| w[0].rect.right < w[1].rect.left));
    }

    #[test]
    fn hit_finds_cells_and_skips_ones_that_cannot_be_pressed() {
        for dpi in SCALES {
            let mut view = sample(2, "");
            view.groups[1].state = ItemState::Busy;
            let l = layout(&view, dpi);
            let center = |item| {
                let c = l.cell(item).unwrap();
                (
                    (c.rect.left + c.rect.right) / 2,
                    (c.rect.top + c.rect.bottom) / 2,
                )
            };
            for item in [
                PanelItem::Mic,
                PanelItem::ShowDesktop,
                PanelItem::Projection(ProjectionMode::Extend),
                PanelItem::Group(7),
                PanelItem::Settings(SettingsPage::QuickPanel),
                PanelItem::Settings(SettingsPage::AppGroups),
            ] {
                let (x, y) = center(item);
                assert_eq!(hit(&l, x, y), Some(item), "dpi {dpi}");
            }
            let (x, y) = center(PanelItem::CursorLock);
            assert_eq!(hit(&l, x, y), None, "disabled");
            let (x, y) = center(PanelItem::Group(8));
            assert_eq!(hit(&l, x, y), None, "busy");
            // the gap between two tiles and the padding are nothing
            let a = l.cell(PanelItem::ShowDesktop).unwrap().rect;
            assert_eq!(hit(&l, a.right, a.top + 5), None);
            assert_eq!(hit(&l, 2, 2), None);
            assert_eq!(hit(&l, -5, 10), None);
            assert_eq!(hit(&l, l.width + 3, 10), None);
        }
    }

    #[test]
    fn cells_are_in_reading_order() {
        let l = layout(&sample(2, ""), 96);
        let kinds: Vec<_> = l.cells.iter().map(|c| c.kind).collect();
        assert_eq!(kinds[0], CellKind::Settings);
        assert_eq!(kinds[1..6], [0, 1, 2, 3, 4].map(CellKind::Tile));
        assert_eq!(kinds[6..10], [0, 1, 2, 3].map(CellKind::Segment));
        assert_eq!(
            kinds[10..],
            [CellKind::EditLink, CellKind::Group(0), CellKind::Group(1)]
        );
    }

    #[test]
    fn an_empty_view_still_lays_out() {
        let l = layout(&PanelView::default(), 96);
        assert!(l.height > l.segmented.bottom);
        assert!(l.empty.is_some());
    }

    #[test]
    fn the_surface_holds_the_shadow_margin() {
        let body = PxRect::from_size(1500, 600, 360, 444);
        let s = surface_rect(body, 96);
        assert_eq!(s.left, 1500 - 57);
        assert_eq!(s.width(), 360 + 114);
        assert_eq!(surface_margin(144), 86);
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
        let low = layout(&sample(1, ""), 96);
        let high = layout(&sample(1, ""), 144);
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
    fn an_auto_hide_taskbar_keeps_the_panel_on_screen_and_clear_of_the_bar() {
        // auto-hide: Windows reports the work area as the whole display
        let monitor = PxRect::from_size(0, 0, 1920, 1080);
        let dpi = 110; // 114 percent
        let l = layout(&sample(1, ""), dpi);
        let m = dock_margin(dpi);
        let plain = dock_rect(monitor, (l.width, l.height), m);
        assert!(plain.bottom <= monitor.bottom && plain.right <= monitor.right);
        // the shadow margin of the window may pass the edge; the body does not
        // (the 1131 seen on a 1080 display was this transparent margin)
        assert_eq!(
            surface_rect(plain, dpi).bottom,
            1080 - m + surface_margin(dpi)
        );
        // the bar that slides in at the bottom no longer covers the panel
        let area = dock_area(monitor, monitor, &[(Edge::Bottom, 48)]);
        assert_eq!(area, PxRect::from_size(0, 0, 1920, 1032));
        let r = dock_rect(area, (l.width, l.height), m);
        assert_eq!(r.bottom, 1080 - 48 - m);
        assert!(r.top >= monitor.top);
        // a bar on the right moves the panel left; one on the top leaves it be
        let right = dock_area(monitor, monitor, &[(Edge::Right, 60)]);
        assert_eq!(
            dock_rect(right, (l.width, l.height), m).right,
            1920 - 60 - m
        );
        assert_eq!(dock_area(monitor, monitor, &[(Edge::Top, 48)]).bottom, 1080);
        // a bar that is always shown already holds its room: nothing changes
        let work = PxRect::from_size(0, 0, 1920, 1032);
        assert_eq!(dock_area(work, monitor, &[(Edge::Bottom, 48)]), work);
        assert_eq!(dock_area(work, monitor, &[]), work);
        // a display of another monitor layout, left of the primary one
        let left = PxRect::from_size(-1920, 0, 1920, 1080);
        let a = dock_area(left, left, &[(Edge::Bottom, 48)]);
        assert_eq!((a.left, a.bottom), (-1920, 1032));
    }

    #[test]
    fn dock_clips_a_panel_larger_than_the_work_area() {
        let work = PxRect::from_size(100, 50, 300, 200);
        let r = dock_rect(work, (360, 400), 12);
        assert_eq!((r.left, r.top, r.right, r.bottom), (100, 50, 400, 250));
    }
}
