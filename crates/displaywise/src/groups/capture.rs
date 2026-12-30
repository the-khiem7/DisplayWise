//! Turning open windows into group entries.
//!
//! The platform lists the windows; the user (or a caller) picks which ones to
//! keep with a filter. Everything here is pure, so it is tested with fake
//! window lists.

use super::{DisplayKey, Entry, RelRect, ShowState};
use displaywise_platform::apps::is_relaunchable;
use displaywise_platform::geometry::PxRect;
use displaywise_platform::{DisplayInfo, WindowInfo};

/// Keeps the windows that can be saved: the ones with a known executable that
/// is not a host for other applications.
pub fn capturable(windows: Vec<WindowInfo>) -> Vec<WindowInfo> {
    windows.into_iter().filter(is_relaunchable).collect()
}

/// Area of the overlap of two rectangles (0 when they do not touch).
fn overlap(a: PxRect, b: PxRect) -> i64 {
    let w = (a.right.min(b.right) - a.left.max(b.left)).max(0) as i64;
    let h = (a.bottom.min(b.bottom) - a.top.max(b.top)).max(0) as i64;
    w * h
}

/// The display a window belongs to: the one under the centre of its frame,
/// else the one it overlaps most, else the primary one.
pub fn display_for(displays: &[DisplayInfo], frame: PxRect) -> Option<usize> {
    let (cx, cy) = (
        frame.left + frame.width() / 2,
        frame.top + frame.height() / 2,
    );
    let monitor = |d: &DisplayInfo| PxRect::from_size(d.x, d.y, d.width, d.height);
    displays
        .iter()
        .position(|d| monitor(d).contains(cx, cy))
        .or_else(|| {
            displays
                .iter()
                .enumerate()
                .map(|(i, d)| (i, overlap(monitor(d), frame)))
                .filter(|(_, area)| *area > 0)
                .max_by_key(|(_, area)| *area)
                .map(|(i, _)| i)
        })
        .or_else(|| super::primary_index(displays))
}

/// Builds the entry that restores a window. `None` when the window has no
/// executable path or there is no display.
pub fn entry_from_window(window: &WindowInfo, displays: &[DisplayInfo]) -> Option<Entry> {
    if !is_relaunchable(window) {
        return None;
    }
    let exe = window.exe_path.as_ref()?;
    let index = display_for(displays, window.frame)?;
    let display = &displays[index];
    Some(Entry {
        exe_path: exe.to_string_lossy().into_owned(),
        args: window.args.clone().unwrap_or_default(),
        show_state: if window.maximized {
            ShowState::Maximized
        } else {
            ShowState::Normal
        },
        dpi: display.dpi,
        display: DisplayKey::of(index, display),
        rect: RelRect::relative_to(window.frame, display.work),
    })
}

/// Captures the windows the filter accepts, in list order. Windows that
/// cannot be saved are skipped whatever the filter says. Pass `|_| true` to
/// capture all. The group editor builds its entries one window at a time,
/// so only the tests use the list form.
#[cfg(test)]
pub fn capture_entries(
    windows: &[WindowInfo],
    displays: &[DisplayInfo],
    filter: impl Fn(&WindowInfo) -> bool,
) -> Vec<Entry> {
    windows
        .iter()
        .filter(|w| filter(w))
        .filter_map(|w| entry_from_window(w, displays))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::groups::tests::display;
    use std::path::PathBuf;

    fn window(id: isize, exe: Option<&str>, frame: PxRect) -> WindowInfo {
        WindowInfo {
            id,
            pid: id as u32 + 100,
            title: format!("synthetic window {id}"),
            exe_path: exe.map(PathBuf::from),
            args: Some(vec!["--flag".to_owned(), "a b".to_owned()]),
            frame,
            maximized: false,
        }
    }

    fn two_displays() -> Vec<DisplayInfo> {
        vec![
            display("D1", 0, 0, 1920, 1080, true),
            display("D2", 1920, 0, 1280, 1024, false),
        ]
    }

    #[test]
    fn display_is_found_by_the_centre_of_the_frame() {
        let d = two_displays();
        assert_eq!(
            display_for(&d, PxRect::from_size(100, 100, 500, 400)),
            Some(0)
        );
        assert_eq!(
            display_for(&d, PxRect::from_size(2000, 100, 500, 400)),
            Some(1)
        );
        // mostly on the second display, centre on the second
        assert_eq!(
            display_for(&d, PxRect::from_size(1800, 100, 600, 400)),
            Some(1)
        );
    }

    #[test]
    fn a_window_with_its_centre_off_every_display_uses_the_largest_overlap() {
        let d = two_displays();
        let frame = PxRect::from_size(1500, 1000, 100, 2000); // centre below all displays
        assert_eq!(display_for(&d, frame), Some(0));
        assert_eq!(
            display_for(&d, PxRect::from_size(5000, 5000, 10, 10)),
            Some(0)
        );
        assert_eq!(display_for(&[], frame), None);
    }

    #[test]
    fn entry_keeps_everything_needed_to_restore() {
        let d = two_displays();
        let mut w = window(
            1,
            Some("C:\\Apps\\editor.exe"),
            PxRect::from_size(2020, 60, 700, 500),
        );
        w.maximized = true;
        let e = entry_from_window(&w, &d).unwrap();
        assert_eq!(e.exe_path, "C:\\Apps\\editor.exe");
        assert_eq!(e.args, vec!["--flag".to_owned(), "a b".to_owned()]);
        assert_eq!(e.show_state, ShowState::Maximized);
        assert_eq!((e.display.name.as_str(), e.display.index), ("D2", 1));
        assert_eq!(e.dpi, 96);
        assert_eq!(
            e.rect,
            RelRect {
                x: 100,
                y: 60,
                width: 700,
                height: 500
            }
        );
    }

    #[test]
    fn unreadable_arguments_store_the_path_only() {
        let d = two_displays();
        let mut w = window(
            1,
            Some("C:\\Apps\\editor.exe"),
            PxRect::from_size(0, 0, 500, 400),
        );
        w.args = None;
        assert!(entry_from_window(&w, &d).unwrap().args.is_empty());
    }

    #[test]
    fn windows_without_a_path_or_display_are_not_captured() {
        let d = two_displays();
        let frame = PxRect::from_size(0, 0, 500, 400);
        assert!(entry_from_window(&window(1, None, frame), &d).is_none());
        assert!(entry_from_window(&window(1, Some("C:\\Apps\\editor.exe"), frame), &[]).is_none());
        let host = window(1, Some("C:\\Win\\ApplicationFrameHost.exe"), frame);
        assert!(entry_from_window(&host, &d).is_none());
    }

    #[test]
    fn filter_picks_windows_and_all_captures_everything() {
        let d = two_displays();
        let frame = PxRect::from_size(0, 0, 500, 400);
        let list = vec![
            window(1, Some("C:\\Apps\\editor.exe"), frame),
            window(2, Some("C:\\Apps\\browser.exe"), frame),
            window(3, None, frame),
        ];
        assert_eq!(capture_entries(&list, &d, |_| true).len(), 2);
        let picked = capture_entries(&list, &d, |w| w.id == 2);
        assert_eq!(picked.len(), 1);
        assert_eq!(picked[0].exe_name(), "browser.exe");
        assert!(capture_entries(&list, &d, |_| false).is_empty());
        assert_eq!(capturable(list).len(), 2);
    }
}
