//! App groups: named sets of applications with the display and rectangle each
//! one had, so the whole set can be started and placed again.
//!
//! This file holds the stored model and the pure placement rules (display
//! lookup, fallback, scaling, clamping). Capturing open windows is in
//! [`capture`], starting and placing a group in [`launch`].

pub mod capture;
#[cfg(all(test, windows))]
mod e2e;
#[cfg(test)]
mod fake;
pub mod launch;
pub mod runner;

use displaywise_platform::geometry::PxRect;
use displaywise_platform::DisplayInfo;
use serde::{Deserialize, Serialize};

/// Smallest width or height a restored window gets, in physical pixels.
pub const MIN_WINDOW_SIZE: i32 = 100;

/// How a window is shown after it is placed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ShowState {
    /// Placed at the saved rectangle.
    #[default]
    Normal,
    /// Placed on the saved display, then maximized.
    Maximized,
}

/// Identity of a display: its device name, with the position in the display
/// list and the size as hints for people reading the file.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DisplayKey {
    /// Device name reported by the system (stable while the wiring is).
    pub name: String,
    /// Position in the display list when the group was saved.
    pub index: usize,
    /// Display width in pixels when the group was saved.
    pub width: u32,
    /// Display height in pixels when the group was saved.
    pub height: u32,
}

impl DisplayKey {
    /// The key of a connected display.
    pub fn of(index: usize, display: &DisplayInfo) -> Self {
        Self {
            name: display.name.clone(),
            index,
            width: display.width,
            height: display.height,
        }
    }
}

/// A rectangle in physical pixels relative to the top left corner of the
/// work area of its display.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RelRect {
    /// Offset from the left edge of the work area.
    pub x: i32,
    /// Offset from the top edge of the work area.
    pub y: i32,
    /// Width in pixels.
    pub width: i32,
    /// Height in pixels.
    pub height: i32,
}

impl RelRect {
    /// Expresses a screen rectangle relative to a work area.
    pub fn relative_to(frame: PxRect, work: PxRect) -> Self {
        Self {
            x: frame.left - work.left,
            y: frame.top - work.top,
            width: frame.width(),
            height: frame.height(),
        }
    }
}

/// One application of a group.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    /// Full path of the executable.
    pub exe_path: String,
    /// Command line arguments, without the executable.
    pub args: Vec<String>,
    /// Normal or maximized.
    pub show_state: ShowState,
    /// Effective DPI of the display when saved; 0 when unknown.
    pub dpi: u32,
    /// Display the window was on.
    pub display: DisplayKey,
    /// Position and size relative to the work area of that display.
    pub rect: RelRect,
}

impl Entry {
    /// File name of the executable without its folder.
    pub fn exe_name(&self) -> &str {
        displaywise_platform::cmdline::file_name(&self.exe_path)
    }
}

/// A named set of applications.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Group {
    /// Identifier, unique inside the configuration.
    pub id: u64,
    /// Name shown in the settings and the tray menu.
    pub name: String,
    /// Applications of the group.
    pub entries: Vec<Entry>,
}

/// The next unused group identifier.
pub fn next_id(groups: &[Group]) -> u64 {
    groups.iter().map(|g| g.id).max().map_or(1, |m| m + 1)
}

/// Adds a group and returns its identifier. An empty name becomes
/// `Group <id>`.
pub fn add_group(groups: &mut Vec<Group>, name: &str, entries: Vec<Entry>) -> u64 {
    let id = next_id(groups);
    let name = name.trim();
    groups.push(Group {
        id,
        name: if name.is_empty() {
            format!("Group {id}")
        } else {
            name.to_owned()
        },
        entries,
    });
    id
}

/// Renames a group; returns false when the identifier is unknown or the name
/// is empty.
pub fn rename_group(groups: &mut [Group], id: u64, name: &str) -> bool {
    let name = name.trim();
    match groups.iter_mut().find(|g| g.id == id) {
        Some(group) if !name.is_empty() => {
            group.name = name.to_owned();
            true
        }
        _ => false,
    }
}

/// Removes a group; returns false when the identifier is unknown.
pub fn remove_group(groups: &mut Vec<Group>, id: u64) -> bool {
    let before = groups.len();
    groups.retain(|g| g.id != id);
    groups.len() != before
}

/// Where an entry goes on the current set of displays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Resolved {
    /// Rectangle in physical pixels of the virtual desktop.
    pub rect: PxRect,
    /// Position in the display list of the display used.
    pub display_index: usize,
    /// True when the saved display is not connected and the primary display
    /// was used instead.
    pub fell_back: bool,
}

/// Finds the saved display by device name.
pub fn find_display(displays: &[DisplayInfo], key: &DisplayKey) -> Option<usize> {
    displays
        .iter()
        .position(|d| !key.name.is_empty() && d.name.eq_ignore_ascii_case(&key.name))
}

/// Index of the primary display, or of the first one when none is flagged.
pub fn primary_index(displays: &[DisplayInfo]) -> Option<usize> {
    if displays.is_empty() {
        None
    } else {
        Some(displays.iter().position(|d| d.primary).unwrap_or(0))
    }
}

/// Scales a saved value to the DPI of the display it is placed on.
fn scale(value: i32, saved_dpi: u32, target_dpi: u32) -> i32 {
    if saved_dpi == 0 || target_dpi == 0 || saved_dpi == target_dpi {
        value
    } else {
        (value as i64 * target_dpi as i64 / saved_dpi as i64) as i32
    }
}

/// Keeps a rectangle inside a work area. A rectangle larger than the area
/// shrinks to it; one hanging over an edge moves back in.
pub fn clamp_into(rect: PxRect, work: PxRect) -> PxRect {
    let min_w = MIN_WINDOW_SIZE.min(work.width());
    let min_h = MIN_WINDOW_SIZE.min(work.height());
    let width = rect.width().clamp(min_w, work.width().max(min_w));
    let height = rect.height().clamp(min_h, work.height().max(min_h));
    let left = rect
        .left
        .clamp(work.left, (work.right - width).max(work.left));
    let top = rect
        .top
        .clamp(work.top, (work.bottom - height).max(work.top));
    PxRect {
        left,
        top,
        right: left + width,
        bottom: top + height,
    }
}

/// Resolves where an entry is placed. The saved display is looked up by
/// name; when it is missing the primary display is used. The saved offset and
/// size are scaled when the display scale changed, then clamped inside the
/// work area. `None` when there is no display at all.
pub fn resolve(entry: &Entry, displays: &[DisplayInfo]) -> Option<Resolved> {
    let (index, fell_back) = match find_display(displays, &entry.display) {
        Some(i) => (i, false),
        None => (primary_index(displays)?, true),
    };
    let display = &displays[index];
    let work = display.work;
    let s = |v: i32| scale(v, entry.dpi, display.dpi);
    let left = work.left + s(entry.rect.x);
    let top = work.top + s(entry.rect.y);
    let wanted = PxRect {
        left,
        top,
        right: left + s(entry.rect.width),
        bottom: top + s(entry.rect.height),
    };
    Some(Resolved {
        rect: clamp_into(wanted, work),
        display_index: index,
        fell_back,
    })
}

/// Moves an entry to another display, keeping its relative position and size
/// (clamped by [`resolve`] at launch time).
pub fn retarget(entry: &mut Entry, index: usize, display: &DisplayInfo) {
    entry.display = DisplayKey::of(index, display);
    entry.dpi = display.dpi;
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn display(
        name: &str,
        x: i32,
        y: i32,
        w: u32,
        h: u32,
        primary: bool,
    ) -> DisplayInfo {
        DisplayInfo {
            name: name.to_owned(),
            x,
            y,
            width: w,
            height: h,
            primary,
            work: PxRect::from_size(x, y, w, h - 40),
            dpi: 96,
        }
    }

    fn entry(name: &str, rect: RelRect) -> Entry {
        Entry {
            exe_path: "C:\\Apps\\editor.exe".to_owned(),
            display: DisplayKey {
                name: name.to_owned(),
                ..Default::default()
            },
            dpi: 96,
            rect,
            ..Default::default()
        }
    }

    fn rel(x: i32, y: i32, width: i32, height: i32) -> RelRect {
        RelRect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn ids_are_unique_and_names_default() {
        let mut groups = Vec::new();
        let a = add_group(&mut groups, "  Code ", vec![]);
        let b = add_group(&mut groups, "", vec![]);
        assert_ne!(a, b);
        assert_eq!(groups[0].name, "Code");
        assert_eq!(groups[1].name, format!("Group {b}"));
        remove_group(&mut groups, a);
        assert!(next_id(&groups) > b, "ids are not reused downwards");
    }

    #[test]
    fn rename_and_remove() {
        let mut groups = Vec::new();
        let id = add_group(&mut groups, "Old", vec![]);
        assert!(rename_group(&mut groups, id, "New"));
        assert!(!rename_group(&mut groups, id, "   "));
        assert!(!rename_group(&mut groups, 99, "X"));
        assert_eq!(groups[0].name, "New");
        assert!(remove_group(&mut groups, id));
        assert!(!remove_group(&mut groups, id));
        assert!(groups.is_empty());
    }

    #[test]
    fn there_is_no_group_limit() {
        let mut groups = Vec::new();
        for _ in 0..500 {
            add_group(&mut groups, "g", vec![]);
        }
        assert_eq!(groups.len(), 500);
        assert_eq!(next_id(&groups), 501);
    }

    #[test]
    fn saved_display_is_found_by_name() {
        let displays = [
            display("D1", 0, 0, 1920, 1080, true),
            display("D2", 1920, 0, 1920, 1080, false),
        ];
        let r = resolve(&entry("d2", rel(10, 20, 800, 600)), &displays).unwrap();
        assert_eq!(r.display_index, 1);
        assert!(!r.fell_back);
        assert_eq!(r.rect, PxRect::from_size(1930, 20, 800, 600));
    }

    #[test]
    fn display_to_the_left_has_negative_coordinates() {
        let displays = [
            display("D1", 0, 0, 1920, 1080, true),
            display("D2", -1920, 0, 1920, 1080, false),
        ];
        let r = resolve(&entry("D2", rel(100, 50, 500, 400)), &displays).unwrap();
        assert_eq!(r.rect, PxRect::from_size(-1820, 50, 500, 400));
    }

    #[test]
    fn missing_display_falls_back_to_the_primary() {
        let displays = [
            display("D2", 1920, 0, 1920, 1080, false),
            display("D1", 0, 0, 1920, 1080, true),
        ];
        let r = resolve(&entry("D9", rel(10, 10, 300, 300)), &displays).unwrap();
        assert!(r.fell_back);
        assert_eq!(r.display_index, 1);
        assert_eq!(r.rect, PxRect::from_size(10, 10, 300, 300));
        let unnamed = resolve(&entry("", rel(0, 0, 300, 300)), &displays).unwrap();
        assert!(unnamed.fell_back);
    }

    #[test]
    fn no_display_gives_nothing() {
        assert!(resolve(&entry("D1", rel(0, 0, 300, 300)), &[]).is_none());
    }

    #[test]
    fn rect_is_clamped_inside_the_work_area() {
        let displays = [display("D1", 0, 0, 1000, 800, true)];
        let work = displays[0].work;
        let over = resolve(&entry("D1", rel(900, 700, 400, 300)), &displays).unwrap();
        assert_eq!(over.rect, PxRect::from_size(600, 460, 400, 300));
        let neg = resolve(&entry("D1", rel(-50, -50, 400, 300)), &displays).unwrap();
        assert_eq!((neg.rect.left, neg.rect.top), (0, 0));
        let huge = resolve(&entry("D1", rel(0, 0, 5000, 5000)), &displays).unwrap();
        assert_eq!(huge.rect, work);
        let tiny = resolve(&entry("D1", rel(0, 0, 1, 1)), &displays).unwrap();
        assert_eq!(tiny.rect.width(), MIN_WINDOW_SIZE);
        assert_eq!(tiny.rect.height(), MIN_WINDOW_SIZE);
    }

    #[test]
    fn saved_values_scale_with_the_display_dpi() {
        let mut d = display("D1", 0, 0, 3000, 2000, true);
        d.dpi = 144;
        let e = entry("D1", rel(100, 60, 600, 300));
        let r = resolve(&e, &[d]).unwrap();
        assert_eq!(r.rect, PxRect::from_size(150, 90, 900, 450));
        let mut unknown = e.clone();
        unknown.dpi = 0;
        let r = resolve(&unknown, &[display("D1", 0, 0, 3000, 2000, true)]).unwrap();
        assert_eq!(r.rect, PxRect::from_size(100, 60, 600, 300));
    }

    #[test]
    fn retarget_changes_the_display_only() {
        let displays = [
            display("D1", 0, 0, 1920, 1080, true),
            display("D2", 1920, 0, 1280, 1024, false),
        ];
        let mut e = entry("D1", rel(10, 20, 300, 200));
        retarget(&mut e, 1, &displays[1]);
        assert_eq!(e.display.name, "D2");
        assert_eq!((e.display.index, e.display.width), (1, 1280));
        assert_eq!(e.rect, rel(10, 20, 300, 200));
        assert_eq!(resolve(&e, &displays).unwrap().display_index, 1);
    }

    #[test]
    fn relative_rect_uses_the_work_area_origin() {
        let work = PxRect::from_size(-1920, 0, 1920, 1040);
        let frame = PxRect::from_size(-1800, 100, 500, 400);
        assert_eq!(RelRect::relative_to(frame, work), rel(120, 100, 500, 400));
    }
}
