//! Window drag events and the pure rules that decide which windows count.
//!
//! The Windows implementation installs a WinEvent hook for the start and end of
//! the system move/size loop (see `windows_drag`). The rules here have no OS
//! calls so they can be tested everywhere.

/// Identifier of a top-level window (the native handle value).
pub type WindowId = isize;

/// Class name of the overlay windows created by this application.
pub const OVERLAY_CLASS: &str = "DisplayWiseOverlay";

/// `EVENT_SYSTEM_MOVESIZESTART`.
pub const EVENT_MOVESIZE_START: u32 = 0x000A;
/// `EVENT_SYSTEM_MOVESIZEEND`.
pub const EVENT_MOVESIZE_END: u32 = 0x000B;
/// `OBJID_WINDOW`: the event concerns the window itself.
pub const OBJID_WINDOW: i32 = 0;

/// Window classes owned by the shell (desktop, taskbar).
const SHELL_CLASSES: [&str; 4] = [
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
];

/// A drag started or ended on a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DragEvent {
    /// The window being moved or sized.
    pub window: WindowId,
    /// True when the move/size loop started, false when it ended.
    pub start: bool,
}

/// Facts about a window that decide whether it is tracked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowFacts {
    /// The window is visible.
    pub visible: bool,
    /// The window is cloaked (for example on another virtual desktop).
    pub cloaked: bool,
    /// The window has the tool-window style.
    pub tool_window: bool,
    /// The window is a child window.
    pub child: bool,
    /// Window class name.
    pub class: String,
}

/// Tells whether a window is an ordinary top-level window the switcher serves.
/// Tool windows, child windows, cloaked or invisible windows, shell windows and
/// the application's own overlay are ignored.
pub fn is_trackable(facts: &WindowFacts) -> bool {
    facts.visible
        && !facts.cloaked
        && !facts.tool_window
        && !facts.child
        && facts.class != OVERLAY_CLASS
        && !SHELL_CLASSES.contains(&facts.class.as_str())
}

/// Turns a raw window event into a drag event.
///
/// `active` holds the window of the drag in progress. A start is reported only
/// for a trackable window; an end is reported only for the window whose start
/// was reported, so unrelated windows never produce an end.
pub fn route_event(
    event: u32,
    id_object: i32,
    window: WindowId,
    trackable: bool,
    active: &mut Option<WindowId>,
) -> Option<DragEvent> {
    if id_object != OBJID_WINDOW || window == 0 {
        return None;
    }
    match event {
        EVENT_MOVESIZE_START if trackable => {
            *active = Some(window);
            Some(DragEvent {
                window,
                start: true,
            })
        }
        EVENT_MOVESIZE_END if *active == Some(window) => {
            *active = None;
            Some(DragEvent {
                window,
                start: false,
            })
        }
        _ => None,
    }
}

/// Handle of a running drag watcher. Dropping it stops the watcher.
pub struct DragWatch {
    stop: Option<Box<dyn FnOnce() + Send>>,
}

impl DragWatch {
    /// Wraps the function that stops the watcher.
    pub fn new(stop: impl FnOnce() + Send + 'static) -> Self {
        Self {
            stop: Some(Box::new(stop)),
        }
    }
}

impl Drop for DragWatch {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            stop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> WindowFacts {
        WindowFacts {
            visible: true,
            cloaked: false,
            tool_window: false,
            child: false,
            class: "EditorWindow".to_owned(),
        }
    }

    #[test]
    fn normal_window_is_tracked() {
        assert!(is_trackable(&facts()));
    }

    #[test]
    fn unsuitable_windows_are_ignored() {
        let cases: [fn(&mut WindowFacts); 7] = [
            |f| f.visible = false,
            |f| f.cloaked = true,
            |f| f.tool_window = true,
            |f| f.child = true,
            |f| f.class = OVERLAY_CLASS.to_owned(),
            |f| f.class = "Shell_TrayWnd".to_owned(),
            |f| f.class = "Progman".to_owned(),
        ];
        for change in cases {
            let mut f = facts();
            change(&mut f);
            assert!(!is_trackable(&f), "{f:?}");
        }
    }

    #[test]
    fn start_then_end_for_same_window() {
        let mut active = None;
        let start = route_event(EVENT_MOVESIZE_START, OBJID_WINDOW, 7, true, &mut active);
        assert_eq!(
            start,
            Some(DragEvent {
                window: 7,
                start: true
            })
        );
        let end = route_event(EVENT_MOVESIZE_END, OBJID_WINDOW, 7, true, &mut active);
        assert_eq!(
            end,
            Some(DragEvent {
                window: 7,
                start: false
            })
        );
        assert_eq!(active, None);
    }

    #[test]
    fn untracked_start_and_foreign_end_are_dropped() {
        let mut active = None;
        assert_eq!(
            route_event(EVENT_MOVESIZE_START, OBJID_WINDOW, 7, false, &mut active),
            None
        );
        assert_eq!(
            route_event(EVENT_MOVESIZE_END, OBJID_WINDOW, 7, true, &mut active),
            None
        );
        route_event(EVENT_MOVESIZE_START, OBJID_WINDOW, 7, true, &mut active);
        assert_eq!(
            route_event(EVENT_MOVESIZE_END, OBJID_WINDOW, 8, true, &mut active),
            None
        );
        assert_eq!(active, Some(7));
    }

    #[test]
    fn non_window_objects_and_null_handles_are_dropped() {
        let mut active = None;
        assert_eq!(
            route_event(EVENT_MOVESIZE_START, -4, 7, true, &mut active),
            None
        );
        assert_eq!(
            route_event(EVENT_MOVESIZE_START, OBJID_WINDOW, 0, true, &mut active),
            None
        );
        assert_eq!(
            route_event(0x8000, OBJID_WINDOW, 7, true, &mut active),
            None
        );
    }

    #[test]
    fn dropping_the_watch_runs_stop_once() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;
        let count = Arc::new(AtomicUsize::new(0));
        let c = Arc::clone(&count);
        drop(DragWatch::new(move || {
            c.fetch_add(1, Ordering::SeqCst);
        }));
        assert_eq!(count.load(Ordering::SeqCst), 1);
    }
}
