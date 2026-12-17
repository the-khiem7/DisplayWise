//! End-to-end tests of app groups on the real desktop (Windows only, all
//! `#[ignore]`).
//!
//! Run with:
//! `cargo test -p displaywise groups::e2e -- --ignored --test-threads=1 --nocapture`
//!
//! The only application these tests start is the `test_window` example of this
//! repository: a program that opens one titled window and keeps it until it is
//! closed. The tests never start, move, resize, focus or close any other
//! program, and they send no mouse or keyboard input. Windows of other
//! programs are never read here. Every case ends after 30 s at most; the
//! example processes are closed at the end of each case and checked for
//! leftovers.

use super::capture::capture_entries;
use super::launch::{run_group, EntryResult, LaunchOptions, PlatformHost};
use super::{resolve, DisplayKey, Entry, Group, RelRect, ShowState};
use displaywise_platform::geometry::PxRect;
use displaywise_platform::{DisplayInfo, Platform, WindowInfo};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;
use std::thread;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};

/// Hard limit of one case.
const CASE_SECONDS: u64 = 30;
const PROGRAM: &str = "test_window.exe";

static START: OnceLock<Instant> = OnceLock::new();
static DEADLINE_MS: AtomicU64 = AtomicU64::new(0);

fn now_ms() -> u64 {
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

fn kill_programs() {
    let _ = Command::new("taskkill")
        .args(["/F", "/IM", PROGRAM])
        .output();
}

/// Starts a case: from now on the process ends after `CASE_SECONDS`.
fn arm() {
    static WATCHDOG: std::sync::Once = std::sync::Once::new();
    DEADLINE_MS.store(now_ms() + CASE_SECONDS * 1000, Ordering::SeqCst);
    WATCHDOG.call_once(|| {
        thread::spawn(|| loop {
            thread::sleep(Duration::from_millis(100));
            let deadline = DEADLINE_MS.load(Ordering::SeqCst);
            if deadline != 0 && now_ms() > deadline {
                eprintln!("E2E ABORT hard timeout of {CASE_SECONDS} s");
                kill_programs();
                std::process::exit(3);
            }
        });
    });
}

fn disarm() {
    DEADLINE_MS.store(0, Ordering::SeqCst);
}

/// Path of the example program built next to the test executable.
fn program_path() -> PathBuf {
    let exe = std::env::current_exe().expect("test executable path");
    // The example is built into an `examples` folder above the test executable.
    let path = exe
        .ancestors()
        .map(|dir| dir.join("examples").join(PROGRAM))
        .find(|candidate| candidate.is_file())
        .unwrap_or_else(|| {
            panic!("build the example first: cargo build -p displaywise --example test_window")
        });
    path
}

fn program_running() -> bool {
    let out = Command::new("tasklist")
        .args(["/FI", &format!("IMAGENAME eq {PROGRAM}"), "/NH"])
        .output()
        .expect("tasklist runs");
    String::from_utf8_lossy(&out.stdout)
        .to_ascii_lowercase()
        .contains(PROGRAM)
}

fn wait_until(ms: u64, mut condition: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < end {
        if condition() {
            return true;
        }
        thread::sleep(Duration::from_millis(50));
    }
    condition()
}

fn near(a: PxRect, b: PxRect, tol: i32) -> bool {
    (a.left - b.left).abs() <= tol
        && (a.top - b.top).abs() <= tol
        && (a.right - b.right).abs() <= tol
        && (a.bottom - b.bottom).abs() <= tol
}

fn rect_str(r: PxRect) -> String {
    format!("({},{} {}x{})", r.left, r.top, r.width(), r.height())
}

/// One case: the platform, the example program path and the cleanup.
struct Rig {
    platform: Box<dyn Platform>,
    program: PathBuf,
    tag: String,
}

impl Rig {
    fn new(case: &str) -> Rig {
        arm();
        let platform = displaywise_platform::current();
        let _ = platform.init_process();
        let rig = Rig {
            platform,
            program: program_path(),
            tag: format!("dw-e2e-{case}-{}", std::process::id()),
        };
        assert!(
            rig.ours().is_empty() && !program_running(),
            "a test window of an earlier run is still open"
        );
        rig
    }

    fn displays(&self) -> Vec<DisplayInfo> {
        self.platform.displays().expect("displays")
    }

    fn primary(&self) -> DisplayInfo {
        let list = self.displays();
        list.iter().find(|d| d.primary).unwrap_or(&list[0]).clone()
    }

    /// Open windows of the example program (the only windows kept here).
    fn ours(&self) -> Vec<WindowInfo> {
        self.ours_listed(false)
    }

    fn ours_listed(&self, with_args: bool) -> Vec<WindowInfo> {
        self.platform
            .top_level_windows(with_args)
            .expect("window list")
            .into_iter()
            .filter(|w| {
                w.exe_path.as_ref().is_some_and(|p| {
                    p.to_string_lossy()
                        .eq_ignore_ascii_case(&self.program.to_string_lossy())
                })
            })
            .collect()
    }

    fn entry(&self, title: &str, rect: PxRect, state: ShowState) -> Entry {
        let d = self.primary();
        Entry {
            exe_path: self.program.to_string_lossy().into_owned(),
            args: vec!["--title".to_owned(), title.to_owned()],
            show_state: state,
            dpi: d.dpi,
            display: DisplayKey::of(0, &d),
            rect: RelRect::relative_to(rect, d.work),
        }
    }

    fn run(&self, group: &Group, timeout_secs: u32) -> Vec<EntryResult> {
        let host = PlatformHost::new(self.platform.as_ref());
        let options = LaunchOptions::with_timeout_secs(timeout_secs);
        run_group(&host, group, &options, &mut |_, _| {})
    }

    fn window(&self, title: &str) -> WindowInfo {
        self.ours()
            .into_iter()
            .find(|w| w.title == title)
            .unwrap_or_else(|| panic!("window {title} is not open"))
    }

    /// Closes every window of the example program and checks nothing is left.
    fn close_all(&self) {
        for w in self.ours() {
            // SAFETY: posts a close request to a window of the example program.
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(w.id as *mut std::ffi::c_void)),
                    WM_CLOSE,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
        let closed = wait_until(8_000, || self.ours().is_empty() && !program_running());
        assert!(closed, "test windows or processes are still running");
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        // A failed case must not leave anything behind.
        if program_running() {
            kill_programs();
        }
        disarm();
    }
}

/// Three distinct rectangles inside a work area.
fn three_rects(work: PxRect) -> [PxRect; 3] {
    let (w, h) = (work.width(), work.height());
    let r = |x: i32, y: i32, rw: i32, rh: i32| {
        PxRect::from_size(
            work.left + w * x / 100,
            work.top + h * y / 100,
            (w * rw / 100) as u32,
            (h * rh / 100) as u32,
        )
    };
    [r(3, 5, 30, 35), r(40, 12, 28, 40), r(15, 52, 34, 30)]
}

#[test]
#[ignore]
fn three_windows_land_on_their_saved_rects_and_are_captured_back() {
    let rig = Rig::new("three");
    let primary = rig.primary();
    let rects = three_rects(primary.work);
    let titles: Vec<String> = (0..3).map(|i| format!("{} w{i}", rig.tag)).collect();
    let group = Group {
        id: 1,
        name: "three".to_owned(),
        entries: (0..3)
            .map(|i| rig.entry(&titles[i], rects[i], ShowState::Normal))
            .collect(),
    };
    let started = Instant::now();
    let results = rig.run(&group, 15);
    eprintln!("E2E three: results {results:?} in {:?}", started.elapsed());
    assert_eq!(results, vec![EntryResult::Placed; 3]);

    assert_eq!(rig.ours().len(), 3, "exactly three windows are open");
    for i in 0..3 {
        let w = rig.window(&titles[i]);
        eprintln!(
            "E2E three: window {i} want {} got {}",
            rect_str(rects[i]),
            rect_str(w.frame)
        );
        assert!(near(w.frame, rects[i], 1), "window {i} is off its rect");
        assert!(!w.maximized);
    }

    // Capture the open windows again: the saved description comes back.
    let entries = capture_entries(&rig.ours_listed(true), &rig.displays(), |_| true);
    assert_eq!(entries.len(), 3);
    for i in 0..3 {
        let e = entries
            .iter()
            .find(|e| e.args.get(1) == Some(&titles[i]))
            .expect("entry for window");
        assert_eq!(e.exe_path, group.entries[i].exe_path);
        assert_eq!(e.args, group.entries[i].args, "arguments are read back");
        assert_eq!(e.show_state, ShowState::Normal);
        assert_eq!(e.display.name, primary.name);
        let back = resolve(e, &rig.displays()).expect("resolves").rect;
        assert!(near(back, rects[i], 1), "captured rect of window {i}");
    }
    rig.close_all();
    eprintln!("E2E three: PASS");
}

#[test]
#[ignore]
fn a_second_launch_of_the_same_group_places_the_new_windows_again() {
    let rig = Rig::new("twice");
    let rects = three_rects(rig.primary().work);
    let group = Group {
        id: 1,
        name: "twice".to_owned(),
        entries: (0..2)
            .map(|i| rig.entry(&format!("{} t{i}", rig.tag), rects[i], ShowState::Normal))
            .collect(),
    };
    assert_eq!(rig.run(&group, 15), vec![EntryResult::Placed; 2]);
    rig.close_all();
    assert_eq!(rig.run(&group, 15), vec![EntryResult::Placed; 2]);
    for (i, rect) in rects.iter().enumerate().take(2) {
        let w = rig.window(&format!("{} t{i}", rig.tag));
        assert!(
            near(w.frame, *rect, 1),
            "window {i} after the second launch"
        );
    }
    rig.close_all();
    eprintln!("E2E twice: PASS");
}

#[test]
#[ignore]
fn a_missing_display_falls_back_to_the_primary_display() {
    let rig = Rig::new("missing");
    let title = format!("{} m", rig.tag);
    let rect = three_rects(rig.primary().work)[0];
    let mut entry = rig.entry(&title, rect, ShowState::Normal);
    entry.display = DisplayKey {
        name: "NoSuchDisplay".to_owned(),
        index: 5,
        width: 1920,
        height: 1080,
    };
    let group = Group {
        id: 1,
        name: "missing".to_owned(),
        entries: vec![entry],
    };
    let results = rig.run(&group, 15);
    assert_eq!(results, vec![EntryResult::DisplayMissing]);
    let w = rig.window(&title);
    let primary = rig.primary();
    eprintln!(
        "E2E missing: want {} got {}",
        rect_str(rect),
        rect_str(w.frame)
    );
    assert!(near(w.frame, rect, 1));
    assert!(primary.work.contains(w.frame.left, w.frame.top));
    rig.close_all();
    eprintln!("E2E missing: PASS");
}

#[test]
#[ignore]
fn a_maximized_entry_ends_up_maximized_on_its_display() {
    let rig = Rig::new("maximized");
    let title = format!("{} x", rig.tag);
    let rect = three_rects(rig.primary().work)[1];
    let group = Group {
        id: 1,
        name: "maximized".to_owned(),
        entries: vec![rig.entry(&title, rect, ShowState::Maximized)],
    };
    assert_eq!(rig.run(&group, 15), vec![EntryResult::Placed]);
    let w = rig.window(&title);
    let m = rig.primary();
    eprintln!("E2E maximized: frame {}", rect_str(w.frame));
    assert!(w.maximized, "the window is maximized");
    let monitor = PxRect::from_size(m.x, m.y, m.width, m.height);
    assert!(monitor.contains(
        w.frame.left + w.frame.width() / 2,
        w.frame.top + w.frame.height() / 2
    ));
    rig.close_all();
    eprintln!("E2E maximized: PASS");
}

#[test]
#[ignore]
fn a_failed_launch_and_a_missing_window_do_not_stop_the_group() {
    let rig = Rig::new("failures");
    let title = format!("{} ok", rig.tag);
    let rects = three_rects(rig.primary().work);
    let mut missing = rig.entry("unused", rects[0], ShowState::Normal);
    missing.exe_path = std::env::temp_dir()
        .join("dw-e2e-no-such-program.exe")
        .to_string_lossy()
        .into_owned();
    let mut windowless = rig.entry("unused", rects[1], ShowState::Normal);
    windowless.args = vec![
        "--no-window".to_owned(),
        "--lifetime".to_owned(),
        "3".to_owned(),
    ];
    let group = Group {
        id: 1,
        name: "failures".to_owned(),
        entries: vec![
            missing,
            windowless,
            rig.entry(&title, rects[2], ShowState::Normal),
        ],
    };
    let started = Instant::now();
    let results = rig.run(&group, 2);
    eprintln!(
        "E2E failures: results {results:?} in {:?}",
        started.elapsed()
    );
    assert!(matches!(results[0], EntryResult::LaunchFailed(_)));
    assert_eq!(results[1], EntryResult::TimedOut);
    assert_eq!(results[2], EntryResult::Placed);
    assert!(started.elapsed() < Duration::from_secs(8));
    assert!(near(rig.window(&title).frame, rects[2], 1));
    rig.close_all();
    eprintln!("E2E failures: PASS");
}
