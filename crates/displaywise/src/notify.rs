//! Feedback for what happens outside the settings window: the native toasts
//! for a group launched from the tray or the quick panel, the cursor lock and
//! release, a saved screenshot and errors, and the step that decides when one
//! is due. Toasts go out through `Platform::show_toast`, so the test fakes
//! record them and nothing is shown in a test.

use crate::cursor::CursorInfo;
use crate::groups::launch::EntryResult;
use crate::groups::runner::{Origin, RunState};
use crate::settings::model;
use displaywise_platform::switcher_panel::DisplayArea;
use displaywise_platform::toast::{ToastAction, ToastSpec, Tone};
use displaywise_platform::{DisplayInfo, Platform};
use std::path::Path;

/// The toast at the end of a group launch: `Code: 2 of 3 placed`, the first
/// problem on the line, and `Show details` when something went wrong.
pub fn group_toast(run: &RunState) -> ToastSpec {
    let (placed, total) = model::placed_count(run);
    let title = format!("{}: {placed} of {total} placed", run.group_name);
    let problem = run
        .results
        .iter()
        .zip(&run.entry_names)
        .find_map(|(r, name)| match r {
            Some(EntryResult::TimedOut) => Some(format!("{name} timed out.")),
            Some(EntryResult::LaunchFailed(_)) => Some(format!("{name} could not start.")),
            Some(EntryResult::PlaceFailed(_)) => Some(format!("{name} could not be placed.")),
            _ => None,
        });
    let moved = run
        .results
        .iter()
        .zip(&run.entry_names)
        .find_map(|(r, name)| {
            matches!(r, Some(EntryResult::DisplayMissing))
                .then(|| format!("{name} went to the primary display."))
        });
    let (tone, icon) = if total > 0 && placed == 0 {
        (Tone::Error, "error-filled")
    } else if placed < total || moved.is_some() {
        (Tone::Warning, "warning-filled")
    } else {
        (Tone::Success, "check-filled")
    };
    let line = problem
        .or(moved)
        .unwrap_or_else(|| "Every window is back in its place.".to_owned());
    let spec = ToastSpec::new(tone, icon, title, line);
    if tone == Tone::Success {
        spec
    } else {
        spec.with_action("Show details", ToastAction::ShowGroupResult(run.group_id))
    }
}

/// The toast when the cursor lock starts.
pub fn lock_toast(displays: &[DisplayInfo], device: &str, hotkey: &str) -> ToastSpec {
    let title = match model::display_number(displays, device) {
        Some(n) => format!("Cursor locked to display {n}"),
        None => format!("Cursor locked to {}", model::short_device(device)),
    };
    let line = if hotkey.trim().is_empty() {
        "Release it from the tray menu.".to_owned()
    } else {
        format!("Press {} to release it.", hotkey.trim())
    };
    ToastSpec::new(Tone::Accent, "cursor-lock-filled", title, line)
}

/// The toast when the cursor lock ends.
pub fn release_toast() -> ToastSpec {
    ToastSpec::new(
        Tone::Neutral,
        "cursor-free",
        "Cursor released",
        "It moves across every display again.",
    )
}

/// The toast after a screenshot was saved, with `Open folder`.
pub fn screenshot_toast(path: &Path) -> ToastSpec {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let spec = ToastSpec::new(Tone::Success, "check-filled", "Screenshot saved", name);
    match path.parent() {
        Some(dir) => spec.with_action("Open folder", ToastAction::OpenFolder(dir.to_path_buf())),
        None => spec,
    }
}

/// An error toast; it stays until it is closed.
pub fn error_toast(title: impl Into<String>, line: impl Into<String>) -> ToastSpec {
    ToastSpec::new(Tone::Error, "error-filled", title, line)
}

/// Shows a toast; a platform without toasts only logs it.
pub fn deliver(platform: &dyn Platform, spec: ToastSpec) {
    if let Err(e) = platform.show_toast(spec.clone()) {
        eprintln!("toast not shown ({e}): {}", spec.title);
    }
}

/// Shows the number badges on every display, numbered as the settings
/// number them (by list position, 1 first).
pub fn identify(
    platform: &dyn Platform,
    displays: &[DisplayInfo],
) -> displaywise_platform::Result<()> {
    let areas: Vec<DisplayArea> = displays
        .iter()
        .enumerate()
        .map(|(i, d)| DisplayArea {
            number: i as u32 + 1,
            ..d.panel_area(i)
        })
        .collect();
    platform.identify_displays(&areas)
}

/// What the end of a launch shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunEnd {
    /// The settings window started it: its toast and card show the result.
    Settings(RunState),
    /// The tray or the panel started it: a native toast.
    Native(ToastSpec),
}

/// Decides when a state change is news. The first look at each state is
/// silent, so starting the app shows nothing.
#[derive(Debug, Default)]
pub struct Feedback {
    lock: Option<Option<String>>,
    lock_error: Option<String>,
    run: Option<(u64, bool)>,
}

impl Feedback {
    /// The toasts for a change of the cursor lock or a new lock error.
    pub fn cursor(
        &mut self,
        info: &CursorInfo,
        displays: &[DisplayInfo],
        hotkey: &str,
    ) -> Vec<ToastSpec> {
        let mut out = Vec::new();
        let now = info.locked_display.clone();
        if let Some(before) = self.lock.replace(now.clone()) {
            match (&before, &now) {
                (None, Some(d)) => out.push(lock_toast(displays, d, hotkey)),
                (Some(_), None) => out.push(release_toast()),
                (Some(a), Some(b)) if a != b => out.push(lock_toast(displays, b, hotkey)),
                _ => {}
            }
        }
        let err = info.lock_error.clone();
        if let Some(before) = self.lock_error.replace(err.clone()) {
            if !err.is_empty() && err != before {
                out.push(error_toast("Could not lock the cursor", err));
            }
        }
        out
    }

    /// The result of a launch when it has just ended.
    pub fn run(&mut self, run: Option<&RunState>, origin: Option<Origin>) -> Option<RunEnd> {
        let run = run?;
        let now = (run.group_id, run.done);
        if self.run == Some(now) {
            return None;
        }
        let first = self.run.is_none();
        self.run = Some(now);
        if !run.done || first {
            return None;
        }
        Some(match origin {
            Some(Origin::Tray) | Some(Origin::Panel) => RunEnd::Native(group_toast(run)),
            _ => RunEnd::Settings(run.clone()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panel::fake::FakePlatform;
    use displaywise_platform::geometry::PxRect;
    use std::path::PathBuf;

    fn run(done: bool, results: Vec<Option<EntryResult>>) -> RunState {
        RunState {
            group_id: 4,
            group_name: "Code".into(),
            entry_names: vec![
                "editor.exe".into(),
                "terminal.exe".into(),
                "notes.exe".into(),
            ],
            results,
            done,
        }
    }

    fn displays() -> Vec<DisplayInfo> {
        let d = |name: &str, x: i32, primary: bool| DisplayInfo {
            name: name.into(),
            x,
            y: 0,
            width: 1920,
            height: 1080,
            primary,
            work: PxRect::from_size(x, 0, 1920, 1040),
            dpi: 96,
        };
        vec![
            d("\\\\.\\DISPLAY1", 0, true),
            d("\\\\.\\DISPLAY2", 1920, false),
        ]
    }

    #[test]
    fn a_launch_toast_counts_and_names_the_first_problem() {
        use EntryResult::*;
        let t = group_toast(&run(true, vec![Some(Placed), Some(TimedOut), Some(Placed)]));
        assert_eq!(t.title, "Code: 2 of 3 placed");
        assert_eq!(t.line, "terminal.exe timed out.");
        assert_eq!(t.tone, Tone::Warning);
        assert_eq!(
            t.action,
            Some(("Show details".into(), ToastAction::ShowGroupResult(4)))
        );
        let ok = group_toast(&run(true, vec![Some(Placed); 3]));
        assert_eq!((ok.tone, ok.action.is_none()), (Tone::Success, true));
        assert_eq!(ok.title, "Code: 3 of 3 placed");
        let none = group_toast(&run(
            true,
            vec![
                Some(LaunchFailed("x".into())),
                Some(TimedOut),
                Some(TimedOut),
            ],
        ));
        assert_eq!(none.tone, Tone::Error);
        assert!(none.sticky());
        assert_eq!(none.line, "editor.exe could not start.");
        let moved = group_toast(&run(
            true,
            vec![Some(Placed), Some(DisplayMissing), Some(Placed)],
        ));
        assert_eq!(moved.tone, Tone::Warning);
        assert_eq!(moved.line, "terminal.exe went to the primary display.");
    }

    #[test]
    fn lock_and_release_toasts_name_the_display_and_the_hotkey() {
        let t = lock_toast(&displays(), "\\\\.\\DISPLAY2", "Ctrl+Alt+L");
        assert_eq!(t.title, "Cursor locked to display 2");
        assert_eq!(t.line, "Press Ctrl+Alt+L to release it.");
        assert_eq!((t.tone, t.icon), (Tone::Accent, "cursor-lock-filled"));
        let gone = lock_toast(&displays(), "\\\\.\\DISPLAY7", "");
        assert_eq!(gone.title, "Cursor locked to DISPLAY7");
        assert_eq!(gone.line, "Release it from the tray menu.");
        assert_eq!(release_toast().icon, "cursor-free");
    }

    #[test]
    fn the_screenshot_toast_shows_the_file_name_and_opens_its_folder() {
        let p = PathBuf::from("shots").join("DisplayWise-2026-03-14-104210.png");
        let t = screenshot_toast(&p);
        assert_eq!(t.line, "DisplayWise-2026-03-14-104210.png");
        assert_eq!(
            t.action,
            Some((
                "Open folder".into(),
                ToastAction::OpenFolder(PathBuf::from("shots"))
            ))
        );
    }

    #[test]
    fn cursor_changes_are_toasted_after_the_first_look() {
        let mut f = Feedback::default();
        let mut info = CursorInfo {
            lock_enabled: true,
            locked_display: Some("\\\\.\\DISPLAY1".into()),
            ..CursorInfo::default()
        };
        assert!(
            f.cursor(&info, &displays(), "Ctrl+Alt+L").is_empty(),
            "silent at start"
        );
        info.locked_display = None;
        let t = f.cursor(&info, &displays(), "Ctrl+Alt+L");
        assert_eq!(t[0].title, "Cursor released");
        assert!(
            f.cursor(&info, &displays(), "Ctrl+Alt+L").is_empty(),
            "once"
        );
        info.locked_display = Some("\\\\.\\DISPLAY1".into());
        assert_eq!(
            f.cursor(&info, &displays(), "Ctrl+Alt+L")[0].title,
            "Cursor locked to display 1"
        );
        info.lock_error = "the system refused the clip".into();
        let t = f.cursor(&info, &displays(), "Ctrl+Alt+L");
        assert_eq!((t.len(), t[0].tone), (1, Tone::Error));
        assert!(f.cursor(&info, &displays(), "Ctrl+Alt+L").is_empty());
    }

    #[test]
    fn a_finished_launch_goes_where_it_was_started() {
        use EntryResult::*;
        let mut f = Feedback::default();
        let running = run(false, vec![Some(Placed), None, None]);
        let done = run(true, vec![Some(Placed), Some(TimedOut), Some(Placed)]);
        assert_eq!(f.run(None, None), None);
        assert_eq!(
            f.run(Some(&running), Some(Origin::Tray)),
            None,
            "first look"
        );
        match f.run(Some(&done), Some(Origin::Tray)) {
            Some(RunEnd::Native(t)) => assert_eq!(t.title, "Code: 2 of 3 placed"),
            other => panic!("{other:?}"),
        }
        assert_eq!(f.run(Some(&done), Some(Origin::Tray)), None, "once");
        f.run(Some(&running), Some(Origin::Settings));
        assert_eq!(
            f.run(Some(&done), Some(Origin::Settings)),
            Some(RunEnd::Settings(done.clone()))
        );
        f.run(Some(&running), Some(Origin::Panel));
        assert!(matches!(
            f.run(Some(&done), Some(Origin::Panel)),
            Some(RunEnd::Native(_))
        ));
        // a finished run seen first at start is old news
        let mut fresh = Feedback::default();
        assert_eq!(fresh.run(Some(&done), Some(Origin::Tray)), None);
    }

    #[test]
    fn identify_numbers_the_displays_as_the_settings_do() {
        let p = FakePlatform::new();
        // device numbers 1 and 2 shown in list order, even when the list
        // starts with the second device
        let mut list = displays();
        list.reverse();
        identify(&p, &list).unwrap();
        assert_eq!(p.identified(), [vec![1, 2]]);
        assert!(p.calls().is_empty());
    }

    #[test]
    fn toasts_go_through_the_platform_and_the_fake_records_them() {
        let p = FakePlatform::new();
        deliver(&p, release_toast());
        deliver(&p, error_toast("Could not launch the group", "it is gone"));
        let titles: Vec<String> = p.toasts().into_iter().map(|t| t.title).collect();
        assert_eq!(titles, ["Cursor released", "Could not launch the group"]);
        assert!(p.calls().is_empty(), "no other call");
    }
}
