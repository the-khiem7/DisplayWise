//! Starting a group: launch every entry, wait for its window, place it.
//!
//! The steps talk to the system through the small [`Host`] trait, so the
//! whole sequence (matching, timeouts, fallback, re-placement) is tested with
//! a scripted fake and a simulated clock.

use super::{resolve, Entry, Group, ShowState};
use displaywise_platform::apps::{match_by_pid, match_window, MatchQuery};
use displaywise_platform::geometry::PxRect;
use displaywise_platform::{DisplayInfo, Platform, WindowId, WindowInfo};
use std::path::Path;
use std::time::{Duration, Instant};

/// Default time to wait for the window of one entry.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(15);

/// Timing of a group launch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LaunchOptions {
    /// How long to wait for the window of each entry, counted from its start.
    pub timeout: Duration,
    /// After this long without a new window, a window of the same executable
    /// that was already open is accepted (the program handed its work to a
    /// running instance).
    pub handoff_grace: Duration,
    /// Pause between two looks at the open windows.
    pub poll: Duration,
    /// Delay before a placed window is checked once more, for programs that
    /// move their own window shortly after it appears.
    pub recheck_after: Duration,
}

impl Default for LaunchOptions {
    fn default() -> Self {
        Self {
            timeout: DEFAULT_TIMEOUT,
            handoff_grace: Duration::from_secs(3),
            poll: Duration::from_millis(100),
            recheck_after: Duration::from_millis(500),
        }
    }
}

impl LaunchOptions {
    /// Options with the given timeout in seconds (at least one second).
    pub fn with_timeout_secs(secs: u32) -> Self {
        Self {
            timeout: Duration::from_secs(u64::from(secs.max(1))),
            ..Self::default()
        }
    }
}

/// What happened to one entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryResult {
    /// The window appeared and was placed on its saved display.
    Placed,
    /// The window was placed on the primary display because the saved display
    /// is not connected.
    DisplayMissing,
    /// No window appeared within the timeout.
    TimedOut,
    /// The program could not be started.
    LaunchFailed(String),
    /// The window appeared but could not be placed.
    PlaceFailed(String),
}

impl EntryResult {
    /// True when the window ended up placed.
    pub fn is_placed(&self) -> bool {
        matches!(self, Self::Placed | Self::DisplayMissing)
    }

    /// Short text for the result list.
    pub fn describe(&self) -> String {
        match self {
            Self::Placed => "placed".to_owned(),
            Self::DisplayMissing => {
                "placed on the primary display (saved display missing)".to_owned()
            }
            Self::TimedOut => "timed out waiting for the window".to_owned(),
            Self::LaunchFailed(why) => format!("launch failed: {why}"),
            Self::PlaceFailed(why) => format!("placement failed: {why}"),
        }
    }
}

/// The system services a launch needs.
pub trait Host {
    /// Connected displays.
    fn displays(&self) -> Result<Vec<DisplayInfo>, String>;
    /// Open application windows (arguments are not needed).
    fn windows(&self) -> Result<Vec<WindowInfo>, String>;
    /// Starts a program and returns its process id.
    fn launch(&self, exe: &Path, args: &[String]) -> Result<u32, String>;
    /// Places a window; a maximized state is applied after the move.
    fn place(&self, window: WindowId, rect: PxRect, state: ShowState) -> Result<(), String>;
    /// Time since an arbitrary start.
    fn now(&self) -> Duration;
    /// Waits.
    fn sleep(&self, time: Duration);
}

/// [`Host`] backed by the platform layer and the real clock.
pub struct PlatformHost<'a> {
    platform: &'a dyn Platform,
    start: Instant,
}

impl<'a> PlatformHost<'a> {
    /// Wraps a platform.
    pub fn new(platform: &'a dyn Platform) -> Self {
        Self {
            platform,
            start: Instant::now(),
        }
    }
}

impl Host for PlatformHost<'_> {
    fn displays(&self) -> Result<Vec<DisplayInfo>, String> {
        self.platform.displays().map_err(|e| e.to_string())
    }

    fn windows(&self) -> Result<Vec<WindowInfo>, String> {
        self.platform
            .top_level_windows(false)
            .map_err(|e| e.to_string())
    }

    fn launch(&self, exe: &Path, args: &[String]) -> Result<u32, String> {
        self.platform.launch(exe, args).map_err(|e| e.to_string())
    }

    fn place(&self, window: WindowId, rect: PxRect, state: ShowState) -> Result<(), String> {
        self.platform
            .place_window(window, rect)
            .map_err(|e| e.to_string())?;
        if state == ShowState::Maximized {
            self.platform
                .maximize_window(window)
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn now(&self) -> Duration {
        self.start.elapsed()
    }

    fn sleep(&self, time: Duration) {
        std::thread::sleep(time);
    }
}

/// An entry that started and waits for its window.
struct Waiting {
    index: usize,
    pid: u32,
    started: Duration,
}

/// A placed window that is looked at once more.
struct Recheck {
    window: WindowId,
    rect: PxRect,
    at: Duration,
}

fn same_frame(a: PxRect, b: PxRect) -> bool {
    (a.left - b.left).abs() <= 1
        && (a.top - b.top).abs() <= 1
        && (a.right - b.right).abs() <= 1
        && (a.bottom - b.bottom).abs() <= 1
}

/// Starts the applications of a group and places their windows.
///
/// Every entry is started first, then the open windows are watched until each
/// entry has its window or its own timeout ran out. `progress` is called once
/// per entry with its final result, in the order the results become known.
/// The returned list has one result per entry, in entry order.
pub fn run_group(
    host: &dyn Host,
    group: &Group,
    options: &LaunchOptions,
    progress: &mut dyn FnMut(usize, &EntryResult),
) -> Vec<EntryResult> {
    let count = group.entries.len();
    let mut results: Vec<Option<EntryResult>> = vec![None; count];
    let mut finish = |results: &mut Vec<Option<EntryResult>>, index: usize, result: EntryResult| {
        progress(index, &result);
        results[index] = Some(result);
    };

    let displays = match host.displays() {
        Ok(list) if !list.is_empty() => list,
        Ok(_) => Vec::new(),
        Err(_) => Vec::new(),
    };
    if displays.is_empty() {
        for index in 0..count {
            finish(
                &mut results,
                index,
                EntryResult::PlaceFailed("no display is available".to_owned()),
            );
        }
        return results.into_iter().flatten().collect();
    }

    let existing: Vec<WindowId> = host
        .windows()
        .map(|list| list.iter().map(|w| w.id).collect())
        .unwrap_or_default();

    let mut waiting: Vec<Waiting> = Vec::new();
    for (index, entry) in group.entries.iter().enumerate() {
        match host.launch(Path::new(&entry.exe_path), &entry.args) {
            Ok(pid) => waiting.push(Waiting {
                index,
                pid,
                started: host.now(),
            }),
            Err(why) => finish(&mut results, index, EntryResult::LaunchFailed(why)),
        }
    }

    let mut claimed: Vec<WindowId> = Vec::new();
    let mut rechecks: Vec<Recheck> = Vec::new();
    while !waiting.is_empty() || !rechecks.is_empty() {
        let windows = host.windows().unwrap_or_default();
        let now = host.now();

        // Windows of the started processes first, then the looser match by
        // program name for the entries that are left.
        let mut matched: Vec<Option<WindowId>> = vec![None; waiting.len()];
        for (slot, wait) in matched.iter_mut().zip(&waiting) {
            *slot = match_by_pid(&windows, wait.pid, &claimed, &existing);
            claimed.extend(*slot);
        }
        for (slot, wait) in matched.iter_mut().zip(&waiting) {
            if slot.is_some() {
                continue;
            }
            let entry: &Entry = &group.entries[wait.index];
            let query = MatchQuery {
                pid: wait.pid,
                exe_name: entry.exe_name(),
                excluded: &claimed,
                existing: &existing,
                allow_existing: now.saturating_sub(wait.started) >= options.handoff_grace,
            };
            *slot = match_window(&windows, &query);
            claimed.extend(*slot);
        }

        let mut still_waiting = Vec::new();
        for (wait, found) in waiting.into_iter().zip(matched) {
            let entry: &Entry = &group.entries[wait.index];
            match found {
                Some(id) => {
                    let Some(target) = resolve(entry, &displays) else {
                        finish(
                            &mut results,
                            wait.index,
                            EntryResult::PlaceFailed("no display is available".to_owned()),
                        );
                        continue;
                    };
                    match host.place(id, target.rect, entry.show_state) {
                        Ok(()) => {
                            let result = if target.fell_back {
                                EntryResult::DisplayMissing
                            } else {
                                EntryResult::Placed
                            };
                            finish(&mut results, wait.index, result);
                            if entry.show_state == ShowState::Normal {
                                rechecks.push(Recheck {
                                    window: id,
                                    rect: target.rect,
                                    at: now + options.recheck_after,
                                });
                            }
                        }
                        Err(why) => finish(&mut results, wait.index, EntryResult::PlaceFailed(why)),
                    }
                }
                None if now.saturating_sub(wait.started) >= options.timeout => {
                    finish(&mut results, wait.index, EntryResult::TimedOut);
                }
                None => still_waiting.push(wait),
            }
        }
        waiting = still_waiting;

        rechecks.retain(|check| {
            if now < check.at {
                return true;
            }
            let moved = windows
                .iter()
                .find(|w| w.id == check.window)
                .is_some_and(|w| !same_frame(w.frame, check.rect));
            if moved {
                let _ = host.place(check.window, check.rect, ShowState::Normal);
            }
            false
        });

        if !waiting.is_empty() || !rechecks.is_empty() {
            host.sleep(options.poll);
        }
    }
    results.into_iter().flatten().collect()
}

#[cfg(test)]
mod tests {
    use super::super::fake::{FakeHost, Script};
    use super::super::tests::display;
    use super::super::{DisplayKey, RelRect};
    use super::*;

    fn entry(exe: &str, display: &str, x: i32, y: i32, state: ShowState) -> Entry {
        Entry {
            exe_path: format!("C:\\Apps\\{exe}"),
            args: vec!["--a".to_owned()],
            show_state: state,
            dpi: 96,
            display: DisplayKey {
                name: display.to_owned(),
                ..Default::default()
            },
            rect: RelRect {
                x,
                y,
                width: 600,
                height: 400,
            },
        }
    }

    fn group(entries: Vec<Entry>) -> Group {
        Group {
            id: 1,
            name: "g".to_owned(),
            entries,
        }
    }

    fn two_displays() -> Vec<DisplayInfo> {
        vec![
            display("D1", 0, 0, 1920, 1080, true),
            display("D2", 1920, 0, 1920, 1080, false),
        ]
    }

    fn run(host: &FakeHost, group: &Group) -> Vec<EntryResult> {
        run_group(host, group, &LaunchOptions::default(), &mut |_, _| {})
    }

    #[test]
    fn a_group_of_three_lands_on_the_saved_rects() {
        let host = FakeHost::new(two_displays());
        host.script("editor.exe", Script::appear(400));
        host.script("browser.exe", Script::appear(900));
        host.script("terminal.exe", Script::appear(50));
        let g = group(vec![
            entry("editor.exe", "D1", 10, 20, ShowState::Normal),
            entry("browser.exe", "D2", 30, 40, ShowState::Normal),
            entry("terminal.exe", "D2", 700, 100, ShowState::Normal),
        ]);
        let results = run(&host, &g);
        assert_eq!(results, vec![EntryResult::Placed; 3]);
        let placed = host.placed();
        assert_eq!(placed.len(), 3);
        let rect_of = |exe: &str| host.rect_of_launch(exe);
        assert_eq!(rect_of("editor.exe"), PxRect::from_size(10, 20, 600, 400));
        assert_eq!(
            rect_of("browser.exe"),
            PxRect::from_size(1950, 40, 600, 400)
        );
        assert_eq!(
            rect_of("terminal.exe"),
            PxRect::from_size(2620, 100, 600, 400)
        );
        assert_eq!(host.launched_args("editor.exe"), vec!["--a".to_owned()]);
    }

    #[test]
    fn progress_reports_each_entry_once() {
        let host = FakeHost::new(two_displays());
        host.script("editor.exe", Script::appear(100));
        let g = group(vec![
            entry("editor.exe", "D1", 0, 0, ShowState::Normal),
            entry("missing.exe", "D1", 0, 0, ShowState::Normal),
        ]);
        host.fail_launch("missing.exe");
        let mut seen = Vec::new();
        run_group(&host, &g, &LaunchOptions::default(), &mut |i, r| {
            seen.push((i, r.clone()))
        });
        assert_eq!(seen.len(), 2);
        assert!(seen.contains(&(0, EntryResult::Placed)));
        assert!(matches!(
            seen.iter().find(|(i, _)| *i == 1),
            Some((_, EntryResult::LaunchFailed(_)))
        ));
    }

    #[test]
    fn a_window_that_never_appears_times_out_without_blocking_the_others() {
        let host = FakeHost::new(two_displays());
        host.script("editor.exe", Script::never());
        host.script("browser.exe", Script::appear(200));
        let g = group(vec![
            entry("editor.exe", "D1", 0, 0, ShowState::Normal),
            entry("browser.exe", "D1", 50, 50, ShowState::Normal),
        ]);
        let results = run(&host, &g);
        assert_eq!(results, vec![EntryResult::TimedOut, EntryResult::Placed]);
        assert!(host.elapsed_ms() >= 15_000 && host.elapsed_ms() < 16_000);
    }

    #[test]
    fn the_timeout_is_configurable() {
        let host = FakeHost::new(two_displays());
        host.script("editor.exe", Script::never());
        let g = group(vec![entry("editor.exe", "D1", 0, 0, ShowState::Normal)]);
        let options = LaunchOptions::with_timeout_secs(2);
        let results = run_group(&host, &g, &options, &mut |_, _| {});
        assert_eq!(results, vec![EntryResult::TimedOut]);
        assert!(host.elapsed_ms() >= 2_000 && host.elapsed_ms() < 3_000);
        assert_eq!(
            LaunchOptions::with_timeout_secs(0).timeout,
            Duration::from_secs(1)
        );
    }

    #[test]
    fn a_failed_launch_is_reported_and_the_rest_continues() {
        let host = FakeHost::new(two_displays());
        host.fail_launch("editor.exe");
        host.script("browser.exe", Script::appear(100));
        let g = group(vec![
            entry("editor.exe", "D1", 0, 0, ShowState::Normal),
            entry("browser.exe", "D1", 0, 0, ShowState::Normal),
        ]);
        let results = run(&host, &g);
        assert!(matches!(results[0], EntryResult::LaunchFailed(_)));
        assert_eq!(results[1], EntryResult::Placed);
    }

    #[test]
    fn a_missing_display_falls_back_to_the_primary_and_is_reported() {
        let host = FakeHost::new(vec![display("D1", 0, 0, 1920, 1080, true)]);
        host.script("editor.exe", Script::appear(100));
        let g = group(vec![entry("editor.exe", "D2", 100, 100, ShowState::Normal)]);
        let results = run(&host, &g);
        assert_eq!(results, vec![EntryResult::DisplayMissing]);
        assert!(results[0].is_placed());
        assert_eq!(
            host.rect_of_launch("editor.exe"),
            PxRect::from_size(100, 100, 600, 400)
        );
    }

    #[test]
    fn a_saved_rect_outside_the_work_area_is_clamped() {
        let host = FakeHost::new(vec![display("D1", 0, 0, 1000, 800, true)]);
        host.script("editor.exe", Script::appear(100));
        let g = group(vec![entry("editor.exe", "D1", 900, 700, ShowState::Normal)]);
        run(&host, &g);
        assert_eq!(
            host.rect_of_launch("editor.exe"),
            PxRect::from_size(400, 360, 600, 400)
        );
    }

    #[test]
    fn a_maximized_entry_is_placed_then_maximized() {
        let host = FakeHost::new(two_displays());
        host.script("editor.exe", Script::appear(100));
        let g = group(vec![entry("editor.exe", "D2", 0, 0, ShowState::Maximized)]);
        assert_eq!(run(&host, &g), vec![EntryResult::Placed]);
        assert_eq!(host.placed()[0].2, ShowState::Maximized);
        assert_eq!(host.rect_of_launch("editor.exe").left, 1920);
    }

    #[test]
    fn handoff_to_a_running_instance_finds_the_new_window_by_executable() {
        let host = FakeHost::new(two_displays());
        host.add_existing("browser.exe", 7_001, 9_999);
        host.script("browser.exe", Script::appear(600).owned_by_other_process());
        let g = group(vec![entry("browser.exe", "D1", 5, 5, ShowState::Normal)]);
        assert_eq!(run(&host, &g), vec![EntryResult::Placed]);
        let placed = host.placed();
        assert_eq!(placed.len(), 1);
        assert_ne!(
            placed[0].0, 7_001,
            "the window that was open before is left alone"
        );
    }

    #[test]
    fn handoff_without_a_new_window_uses_the_open_one_after_the_grace_time() {
        let host = FakeHost::new(two_displays());
        host.add_existing("browser.exe", 7_001, 9_999);
        host.script("browser.exe", Script::never());
        let g = group(vec![entry("browser.exe", "D1", 5, 5, ShowState::Normal)]);
        assert_eq!(run(&host, &g), vec![EntryResult::Placed]);
        assert_eq!(host.placed()[0].0, 7_001);
        assert!(host.elapsed_ms() >= 3_000 && host.elapsed_ms() < 4_000);
    }

    #[test]
    fn two_entries_of_one_program_get_two_windows() {
        let host = FakeHost::new(two_displays());
        host.script("editor.exe", Script::appear(100).windows(2));
        let g = group(vec![
            entry("editor.exe", "D1", 0, 0, ShowState::Normal),
            entry("editor.exe", "D1", 300, 300, ShowState::Normal),
        ]);
        assert_eq!(run(&host, &g), vec![EntryResult::Placed; 2]);
        let placed = host.placed();
        assert_eq!(placed.len(), 2);
        assert_ne!(placed[0].0, placed[1].0);
    }

    #[test]
    fn an_entry_without_a_window_does_not_take_the_window_of_another_entry_of_the_same_program() {
        let host = FakeHost::new(two_displays());
        host.script(
            "editor.exe",
            Script::appear(100).silent_with_arg("--silent"),
        );
        let mut silent = entry("editor.exe", "D1", 0, 0, ShowState::Normal);
        silent.args = vec!["--silent".to_owned()];
        let g = group(vec![
            silent,
            entry("editor.exe", "D1", 300, 300, ShowState::Normal),
        ]);
        let options = LaunchOptions::with_timeout_secs(2);
        let results = run_group(&host, &g, &options, &mut |_, _| {});
        assert_eq!(results, vec![EntryResult::TimedOut, EntryResult::Placed]);
        assert_eq!(host.placed()[0].1, PxRect::from_size(300, 300, 600, 400));
    }

    #[test]
    fn a_window_that_moves_itself_after_the_first_placement_is_placed_again() {
        let host = FakeHost::new(two_displays());
        host.script("editor.exe", Script::appear(100).moves_itself_once());
        let g = group(vec![entry("editor.exe", "D1", 10, 10, ShowState::Normal)]);
        assert_eq!(run(&host, &g), vec![EntryResult::Placed]);
        assert_eq!(host.placed().len(), 2);
        assert_eq!(
            host.rect_of_launch("editor.exe"),
            PxRect::from_size(10, 10, 600, 400)
        );
    }

    #[test]
    fn a_failing_placement_is_reported() {
        let host = FakeHost::new(two_displays());
        host.script("editor.exe", Script::appear(100));
        host.fail_place();
        let g = group(vec![entry("editor.exe", "D1", 0, 0, ShowState::Normal)]);
        assert!(matches!(run(&host, &g)[0], EntryResult::PlaceFailed(_)));
    }

    #[test]
    fn without_displays_nothing_is_launched() {
        let host = FakeHost::new(Vec::new());
        let g = group(vec![entry("editor.exe", "D1", 0, 0, ShowState::Normal)]);
        let results = run(&host, &g);
        assert!(matches!(results[0], EntryResult::PlaceFailed(_)));
        assert!(host.launches().is_empty());
    }

    #[test]
    fn an_empty_group_finishes_at_once() {
        let host = FakeHost::new(two_displays());
        assert!(run(&host, &group(Vec::new())).is_empty());
    }

    #[test]
    fn result_texts_are_readable() {
        assert_eq!(EntryResult::Placed.describe(), "placed");
        assert!(EntryResult::TimedOut.describe().contains("timed out"));
        assert!(EntryResult::LaunchFailed("x".into())
            .describe()
            .contains("launch failed: x"));
        assert!(EntryResult::DisplayMissing.describe().contains("primary"));
        assert!(!EntryResult::TimedOut.is_placed());
    }
}
