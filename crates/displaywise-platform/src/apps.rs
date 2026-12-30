//! Facts about open application windows, and the pure rules for which of them
//! can be saved in an app group and found again after a launch.

use crate::cmdline::file_name;
use crate::drag::WindowId;
use crate::geometry::PxRect;
use std::path::PathBuf;

/// Executables that host windows of other applications. Their windows cannot
/// be started again from the executable path.
const HOST_EXECUTABLES: [&str; 1] = ["applicationframehost.exe"];

/// An open top-level application window as seen from another process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowInfo {
    /// Window handle value.
    pub id: WindowId,
    /// Process that owns the window.
    pub pid: u32,
    /// Window title.
    pub title: String,
    /// Full path of the executable, when the system lets this process read it.
    pub exe_path: Option<PathBuf>,
    /// Command line arguments without the executable, when they could be read.
    pub args: Option<Vec<String>>,
    /// Visible frame in physical pixels of the virtual desktop.
    pub frame: PxRect,
    /// The window is maximized.
    pub maximized: bool,
}

impl WindowInfo {
    /// File name of the executable in lower case, when known.
    pub fn exe_name_lower(&self) -> Option<String> {
        self.exe_path
            .as_ref()
            .map(|p| file_name(&p.to_string_lossy()).to_ascii_lowercase())
    }
}

/// Class name of a classic console window (`conhost`).
pub const CONSOLE_CLASS: &str = "ConsoleWindowClass";

/// True for a console window. Its program is a shell or a command line tool
/// started from it; starting that program again from a group would open a
/// console or run the tool, so console windows are never offered.
pub fn is_console_class(class: &str) -> bool {
    class == CONSOLE_CLASS
}

/// Tells whether a window can be saved in a group: its executable path is
/// known and it is not a host process for other applications.
pub fn is_relaunchable(window: &WindowInfo) -> bool {
    match window.exe_name_lower() {
        Some(name) => !HOST_EXECUTABLES.contains(&name.as_str()),
        None => false,
    }
}

/// How a window is found among the open ones after its application started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchQuery<'a> {
    /// Process id returned by the launch.
    pub pid: u32,
    /// File name of the executable, compared without regard to case.
    pub exe_name: &'a str,
    /// Windows that already exist and belong to somebody else: handles that
    /// were open before the launch or were taken by another entry.
    pub excluded: &'a [WindowId],
    /// Windows that were open before the launch; they only match when
    /// `allow_existing` is set.
    pub existing: &'a [WindowId],
    /// Accept a window that was open before the launch. Used when the started
    /// process handed its work to an instance that was already running.
    pub allow_existing: bool,
}

/// A window of the started process that did not exist before the launch. A
/// caller with several entries asks this for all of them before the looser
/// [match_window], so an entry whose program shows no window cannot take the
/// window of another entry that uses the same program.
pub fn match_by_pid(
    windows: &[WindowInfo],
    pid: u32,
    excluded: &[WindowId],
    existing: &[WindowId],
) -> Option<WindowId> {
    windows
        .iter()
        .find(|w| w.pid == pid && !excluded.contains(&w.id) && !existing.contains(&w.id))
        .map(|w| w.id)
}

/// Picks the window an entry started. Order of preference:
/// 1. a window of the started process;
/// 2. a window of the same executable that did not exist before the launch;
/// 3. with `allow_existing`, a window of the same executable that did.
///
/// Windows listed in `excluded` are never returned. The first match in list
/// order wins inside each step.
pub fn match_window(windows: &[WindowInfo], query: &MatchQuery<'_>) -> Option<WindowId> {
    let free = |w: &&WindowInfo| !query.excluded.contains(&w.id);
    let same_exe = |w: &&WindowInfo| {
        w.exe_name_lower()
            .is_some_and(|n| n.eq_ignore_ascii_case(query.exe_name))
    };
    let is_new = |w: &&WindowInfo| !query.existing.contains(&w.id);
    windows
        .iter()
        .filter(free)
        .find(|w| w.pid == query.pid && is_new(w))
        .or_else(|| {
            windows
                .iter()
                .filter(free)
                .find(|w| same_exe(w) && is_new(w))
        })
        .or_else(|| {
            if query.allow_existing {
                windows.iter().filter(free).find(same_exe)
            } else {
                None
            }
        })
        .map(|w| w.id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn win(id: WindowId, pid: u32, exe: Option<&str>) -> WindowInfo {
        WindowInfo {
            id,
            pid,
            title: format!("window {id}"),
            exe_path: exe.map(PathBuf::from),
            args: None,
            frame: PxRect::from_size(0, 0, 400, 300),
            maximized: false,
        }
    }

    fn query<'a>(
        pid: u32,
        exe: &'a str,
        excluded: &'a [WindowId],
        existing: &'a [WindowId],
        allow_existing: bool,
    ) -> MatchQuery<'a> {
        MatchQuery {
            pid,
            exe_name: exe,
            excluded,
            existing,
            allow_existing,
        }
    }

    #[test]
    fn relaunchable_needs_an_exe_path_and_no_host() {
        assert!(is_relaunchable(&win(1, 1, Some("C:\\Apps\\editor.exe"))));
        assert!(!is_relaunchable(&win(1, 1, None)));
        assert!(!is_relaunchable(&win(
            1,
            1,
            Some("C:\\Windows\\System32\\ApplicationFrameHost.exe")
        )));
    }

    #[test]
    fn process_id_wins_over_executable_name() {
        let list = [
            win(1, 10, Some("C:\\Apps\\editor.exe")),
            win(2, 20, Some("C:\\Apps\\editor.exe")),
        ];
        assert_eq!(
            match_window(&list, &query(20, "editor.exe", &[], &[], false)),
            Some(2)
        );
    }

    #[test]
    fn pid_only_match_ignores_other_processes_of_the_same_program() {
        let list = [
            win(1, 10, Some("C:\\Apps\\editor.exe")),
            win(2, 20, Some("C:\\Apps\\editor.exe")),
        ];
        assert_eq!(match_by_pid(&list, 20, &[], &[]), Some(2));
        assert_eq!(match_by_pid(&list, 30, &[], &[]), None);
        assert_eq!(match_by_pid(&list, 20, &[2], &[]), None);
        assert_eq!(match_by_pid(&list, 20, &[], &[2]), None);
    }

    #[test]
    fn handoff_matches_a_new_window_of_the_same_executable() {
        let list = [
            win(1, 10, Some("C:\\Apps\\Browser.exe")),
            win(2, 10, Some("C:\\Apps\\Browser.exe")),
        ];
        // the started process (pid 99) already exited; window 2 is new
        let q = query(99, "browser.exe", &[], &[1], false);
        assert_eq!(match_window(&list, &q), Some(2));
    }

    #[test]
    fn old_windows_match_only_when_allowed() {
        let list = [win(1, 10, Some("C:\\Apps\\browser.exe"))];
        assert_eq!(
            match_window(&list, &query(99, "browser.exe", &[], &[1], false)),
            None
        );
        assert_eq!(
            match_window(&list, &query(99, "browser.exe", &[], &[1], true)),
            Some(1)
        );
    }

    #[test]
    fn claimed_windows_are_skipped() {
        let list = [
            win(1, 10, Some("C:\\Apps\\editor.exe")),
            win(2, 10, Some("C:\\Apps\\editor.exe")),
        ];
        assert_eq!(
            match_window(&list, &query(10, "editor.exe", &[1], &[], false)),
            Some(2)
        );
        assert_eq!(
            match_window(&list, &query(10, "editor.exe", &[1, 2], &[], true)),
            None
        );
    }

    #[test]
    fn other_executables_never_match() {
        let list = [win(1, 10, Some("C:\\Apps\\terminal.exe")), win(2, 11, None)];
        assert_eq!(
            match_window(&list, &query(99, "editor.exe", &[], &[], true)),
            None
        );
    }

    #[test]
    fn a_window_of_the_started_process_that_pre_existed_is_not_taken() {
        // handle reuse or a process id seen before the launch must not match
        let list = [win(1, 10, Some("C:\\Apps\\editor.exe"))];
        assert_eq!(
            match_window(&list, &query(10, "editor.exe", &[], &[1], false)),
            None
        );
    }

    #[test]
    fn console_windows_are_told_apart_by_their_class() {
        assert!(is_console_class("ConsoleWindowClass"));
        assert!(!is_console_class("CASCADIA_HOSTING_WINDOW_CLASS"));
        assert!(!is_console_class("Notepad"));
    }
}
