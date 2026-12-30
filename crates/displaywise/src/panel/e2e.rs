//! End-to-end tests of the quick panel on the real desktop (Windows only, all
//! `#[ignore]`).
//!
//! Run with:
//! `cargo build -p displaywise --example test_window`, then
//! `cargo test -p displaywise panel::e2e -- --ignored --test-threads=1 --nocapture`
//!
//! Safety rules, enforced before every injected input:
//! - simulated mouse input goes only to the panel window and to the harness
//!   window of this test (both belong to this process); the window under the
//!   point must belong to this process, else the process ends;
//! - nothing is sent to any other window; no key input is sent (Esc is posted
//!   to the panel window as a message);
//! - actions that change the desktop (show desktop, display mode, screen
//!   recorder) are faked and only counted; the real microphone and the real
//!   screenshot are used only in their own cases, the first with a guard that
//!   restores the mute state on every path, the second into a temporary
//!   folder, with the file deleted at once and never opened;
//! - a hard timeout of 30 s per case, which also restores the microphone.

use super::fake::FakePlatform;
use super::model::Model;
use super::{PanelHandle, PanelSettings};
use crate::groups::launch::EntryResult;
use crate::groups::runner::GroupRunner;
use crate::groups::{add_group, DisplayKey, Entry, Group, RelRect, ShowState};
use displaywise_platform::geometry::PxRect;
use displaywise_platform::panel_host::CloseReason;
use displaywise_platform::panel_layout::{layout, surface_margin, surface_rect, PanelItem};
use displaywise_platform::{DisplayInfo, Platform, ProjectionMode, WindowInfo};
use std::ffi::c_void;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicI8, AtomicU64, Ordering};
use std::sync::mpsc::channel;
use std::sync::{Arc, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{GetCurrentProcessId, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEINPUT,
    VK_ESCAPE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, EnumWindows, GetClassNameW,
    GetClientRect, GetCursorPos, GetForegroundWindow, GetMessageW, GetWindowLongPtrW,
    GetWindowRect, GetWindowThreadProcessId, IsWindow, IsWindowVisible, PostMessageW,
    PostThreadMessageW, RegisterClassExW, SetCursorPos, SetForegroundWindow, ShowWindow,
    TranslateMessage, WindowFromPoint, GWL_EXSTYLE, MSG, SW_SHOW, WM_CLOSE, WM_KEYDOWN, WM_QUIT,
    WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_OVERLAPPEDWINDOW,
};

const CASE_SECONDS: u64 = 30;
const PROGRAM: &str = "test_window.exe";
const PANEL_CLASS: &str = "DisplayWiseQuickPanel";
const HARNESS_CLASS: &str = "DwPanelE2eHarness";

static START: OnceLock<Instant> = OnceLock::new();
static DEADLINE_MS: AtomicU64 = AtomicU64::new(0);
static BUTTON_DOWN: AtomicBool = AtomicBool::new(false);
/// Mute state of the default microphone before a case: -1 not recorded.
static MIC_ORIGINAL: AtomicI8 = AtomicI8::new(-1);

fn now_ms() -> u64 {
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

fn kill_programs() {
    let _ = Command::new("taskkill")
        .args(["/F", "/IM", PROGRAM])
        .output();
}

/// Puts the microphone back to the state recorded before the case and reads
/// it back. Safe to call any number of times.
fn restore_mic(context: &str) {
    let original = MIC_ORIGINAL.load(Ordering::SeqCst);
    if original < 0 {
        return;
    }
    let want = original == 1;
    let platform = displaywise_platform::current();
    let result = platform
        .set_mic_muted(want)
        .and_then(|()| platform.mic_muted());
    match result {
        Ok(now) if now == want => {
            eprintln!("MIC restored ({context}): original muted={want}, final muted={now}");
        }
        other => eprintln!("MIC RESTORE PROBLEM ({context}): wanted muted={want}, got {other:?}"),
    }
}

fn release_if_down() {
    if BUTTON_DOWN.swap(false, Ordering::SeqCst) {
        send_mouse(MOUSEEVENTF_LEFTUP);
    }
}

fn arm() {
    static WATCHDOG: std::sync::Once = std::sync::Once::new();
    DEADLINE_MS.store(now_ms() + CASE_SECONDS * 1000, Ordering::SeqCst);
    WATCHDOG.call_once(|| {
        thread::spawn(|| loop {
            thread::sleep(Duration::from_millis(100));
            let deadline = DEADLINE_MS.load(Ordering::SeqCst);
            if deadline != 0 && now_ms() > deadline {
                eprintln!("E2E ABORT hard timeout of {CASE_SECONDS} s");
                release_if_down();
                restore_mic("timeout");
                kill_programs();
                std::process::exit(3);
            }
        });
    });
}

fn disarm() {
    DEADLINE_MS.store(0, Ordering::SeqCst);
}

/// Stops the run: used when a safety rule is violated.
fn abort(why: &str) -> ! {
    eprintln!("E2E ABORT {why}");
    release_if_down();
    restore_mic("abort");
    kill_programs();
    std::process::exit(4);
}

fn send_mouse(flags: windows::Win32::UI::Input::KeyboardAndMouse::MOUSE_EVENT_FLAGS) {
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    // SAFETY: one fully initialised input record and its size.
    unsafe { SendInput(&[input], std::mem::size_of::<INPUT>() as i32) };
}

fn rect_of(r: RECT) -> PxRect {
    PxRect {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    }
}

fn owned(h: HWND) -> bool {
    if h.0.is_null() {
        return false;
    }
    let mut pid = 0u32;
    // SAFETY: valid out pointer.
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    // SAFETY: plain query.
    pid == unsafe { GetCurrentProcessId() }
}

fn class_of(h: HWND) -> String {
    let mut name = [0u16; 128];
    // SAFETY: buffer and its length match.
    let n = unsafe { GetClassNameW(h, &mut name) }.max(0) as usize;
    String::from_utf16_lossy(&name[..n])
}

fn hwnd(value: isize) -> HWND {
    HWND(value as *mut c_void)
}

fn outer_rect(h: HWND) -> PxRect {
    let mut r = RECT::default();
    // SAFETY: valid out pointer.
    let _ = unsafe { GetWindowRect(h, &mut r) };
    rect_of(r)
}

fn wait_until(ms: u64, mut f: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + Duration::from_millis(ms);
    loop {
        if f() {
            return true;
        }
        if Instant::now() >= end {
            return false;
        }
        thread::sleep(Duration::from_millis(15));
    }
}

fn near(a: PxRect, b: PxRect, tol: i32) -> bool {
    (a.left - b.left).abs() <= tol
        && (a.top - b.top).abs() <= tol
        && (a.right - b.right).abs() <= tol
        && (a.bottom - b.bottom).abs() <= tol
}

fn inside(inner: PxRect, outer: PxRect) -> bool {
    inner.left >= outer.left
        && inner.top >= outer.top
        && inner.right <= outer.right
        && inner.bottom <= outer.bottom
}

fn rect_str(r: PxRect) -> String {
    format!("{},{} {}x{}", r.left, r.top, r.width(), r.height())
}

fn foreground_owned() -> bool {
    // SAFETY: a read.
    owned(unsafe { GetForegroundWindow() })
}

/// The window of this harness: a small topmost window with its own message
/// loop. It is the place the foreground returns to when the panel closes and
/// the target of the click-outside check.
struct Harness {
    hwnd: isize,
    tid: u32,
    join: Option<JoinHandle<()>>,
}

unsafe extern "system" fn harness_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    DefWindowProcW(h, m, w, l)
}

impl Harness {
    fn open(area: PxRect) -> Harness {
        let (tx, rx) = channel();
        let join = thread::spawn(move || {
            // SAFETY: creates, shows and pumps a window owned by this thread.
            unsafe {
                let hi = GetModuleHandleW(None).expect("module handle");
                let class = w!("DwPanelE2eHarness");
                let wc = WNDCLASSEXW {
                    cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                    lpfnWndProc: Some(harness_proc),
                    hInstance: hi.into(),
                    lpszClassName: class,
                    ..Default::default()
                };
                RegisterClassExW(&wc);
                let h = CreateWindowExW(
                    WS_EX_TOPMOST,
                    class,
                    w!("DisplayWise panel test harness"),
                    WS_OVERLAPPEDWINDOW,
                    area.left,
                    area.top,
                    area.width(),
                    area.height(),
                    None,
                    None,
                    Some(hi.into()),
                    None,
                )
                .expect("create harness window");
                let _ = ShowWindow(h, SW_SHOW);
                let _ = tx.send((h.0 as isize, GetCurrentThreadId()));
                let mut m = MSG::default();
                while GetMessageW(&mut m, None, 0, 0).0 > 0 {
                    let _ = TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
                let _ = DestroyWindow(h);
            }
        });
        let (hwnd, tid) = rx.recv().expect("harness thread");
        Harness {
            hwnd,
            tid,
            join: Some(join),
        }
    }

    fn h(&self) -> HWND {
        hwnd(self.hwnd)
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        // SAFETY: ends the loop of the thread that owns the window.
        unsafe {
            let _ = PostThreadMessageW(self.tid, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

/// Windows of this process with the given class name.
fn windows_of_class(class: &str) -> Vec<HWND> {
    struct Search {
        class: String,
        found: Vec<HWND>,
    }
    unsafe extern "system" fn each(h: HWND, data: LPARAM) -> windows::core::BOOL {
        // SAFETY: `data` is the address of the Search passed below.
        let search = unsafe { &mut *(data.0 as *mut Search) };
        if owned(h) && class_of(h) == search.class {
            search.found.push(h);
        }
        true.into()
    }
    let mut search = Search {
        class: class.to_owned(),
        found: Vec::new(),
    };
    // SAFETY: the callback only runs during this call.
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut search as *mut Search as isize)) };
    search.found
}

fn program_path() -> PathBuf {
    let exe = std::env::current_exe().expect("test executable path");
    exe.ancestors()
        .map(|dir| dir.join("examples").join(PROGRAM))
        .find(|candidate| candidate.is_file())
        .unwrap_or_else(|| {
            panic!("build the example first: cargo build -p displaywise --example test_window")
        })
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

/// Restores the microphone when dropped, on every path including a panic.
struct MicGuard;

impl MicGuard {
    /// Records the state. `None` when the computer has no capture device.
    fn arm(platform: &dyn Platform) -> (MicGuard, Option<bool>) {
        let original = match platform.mic_muted() {
            Ok(m) => Some(m),
            Err(displaywise_platform::PlatformError::NoDevice) => None,
            Err(e) => panic!("the microphone state cannot be read: {e}"),
        };
        MIC_ORIGINAL.store(original.map_or(-1, i8::from), Ordering::SeqCst);
        (MicGuard, original)
    }
}

impl Drop for MicGuard {
    fn drop(&mut self) {
        restore_mic("guard");
        MIC_ORIGINAL.store(-1, Ordering::SeqCst);
    }
}

/// One case: the faked platform over the real one, the panel and the harness.
struct Rig {
    platform: Arc<FakePlatform>,
    runner: GroupRunner,
    panel: PanelHandle,
    harness: Harness,
    primary: DisplayInfo,
    settings: PanelSettings,
    groups: Vec<(u64, String)>,
    cursor: (i32, i32),
}

impl Rig {
    fn new(case: &str, settings: PanelSettings, groups: Vec<Group>) -> Rig {
        arm();
        let real = displaywise_platform::current();
        let _ = real.init_process();
        assert!(
            windows_of_class(PANEL_CLASS).is_empty() && !program_running(),
            "a panel or test window of an earlier run is still open"
        );
        let platform = Arc::new(FakePlatform::over(real));
        let displays = platform.displays().expect("displays");
        let primary = displays
            .iter()
            .find(|d| d.primary)
            .unwrap_or(&displays[0])
            .clone();
        // top left corner of the work area, clear of the bottom right dock
        let area = PxRect::from_size(primary.work.left + 40, primary.work.top + 40, 420, 260);
        let harness = Harness::open(area);
        let runner = GroupRunner::new(platform.clone(), || {});
        runner.sync(&groups, 10);
        let list: Vec<(u64, String)> = groups.iter().map(|g| (g.id, g.name.clone())).collect();
        let panel = PanelHandle::spawn(
            platform.clone(),
            runner.clone(),
            settings.clone(),
            list.clone(),
        );
        let mut p = POINT::default();
        // SAFETY: valid out pointer; a read.
        let _ = unsafe { GetCursorPos(&mut p) };
        eprintln!(
            "CASE {case}: primary {} dpi {}",
            rect_str(primary.work),
            primary.dpi
        );
        Rig {
            platform,
            runner,
            panel,
            harness,
            primary,
            settings,
            groups: list,
            cursor: (p.x, p.y),
        }
    }

    /// Makes the harness window the foreground window with one real click
    /// on it. Stops when the click cannot reach it.
    fn focus_harness(&self) {
        let r = outer_rect(self.harness.h());
        let (x, y) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
        self.click_at(x, y, Some(self.harness.h()));
        if !wait_until(2000, foreground_owned) {
            abort("the harness window did not become the foreground window");
        }
    }

    /// One real left click at a point. `expect` is the window that must be
    /// under the point; any window of another process there ends the run.
    fn click_at(&self, x: i32, y: i32, expect: Option<HWND>) {
        // SAFETY: a read.
        let under = unsafe { WindowFromPoint(POINT { x, y }) };
        if !owned(under) || expect.is_some_and(|e| e != under) {
            abort(&format!(
                "window under the click point is not ours (class {})",
                class_of(under)
            ));
        }
        if !foreground_owned() && expect != Some(self.harness.h()) {
            abort("the foreground window is not ours");
        }
        // SAFETY: moves the cursor; the point was checked above.
        let _ = unsafe { SetCursorPos(x, y) };
        thread::sleep(Duration::from_millis(40));
        BUTTON_DOWN.store(true, Ordering::SeqCst);
        send_mouse(MOUSEEVENTF_LEFTDOWN);
        thread::sleep(Duration::from_millis(50));
        send_mouse(MOUSEEVENTF_LEFTUP);
        BUTTON_DOWN.store(false, Ordering::SeqCst);
        thread::sleep(Duration::from_millis(60));
    }

    fn wait_open(&self) -> HWND {
        assert!(
            wait_until(5000, || {
                let i = self.panel.info();
                i.open && i.window != 0 && wait_visible(i.window)
            }),
            "the panel did not open"
        );
        hwnd(self.panel.info().window)
    }

    fn wait_closed(&self) -> Option<CloseReason> {
        assert!(
            wait_until(5000, || !self.panel.info().open),
            "the panel did not close"
        );
        self.panel.info().last_close
    }

    /// Screen position of the middle of a control of the open panel. The
    /// window is the body plus the shadow margin, so the body starts at the
    /// margin inside the client area.
    fn button_center(&self, item: PanelItem, panel: HWND) -> (i32, i32) {
        let info = self.panel.info();
        let view = Model::new().view(&self.groups, false);
        let l = layout(&view, info.dpi);
        let cell = l
            .cell(item)
            .unwrap_or_else(|| panic!("no control {item:?}"));
        let mut origin = POINT::default();
        // SAFETY: valid out pointer; the panel window is open.
        let _ = unsafe { ClientToScreen(panel, &mut origin) };
        let m = surface_margin(info.dpi);
        (
            origin.x + m + (cell.rect.left + cell.rect.right) / 2,
            origin.y + m + (cell.rect.top + cell.rect.bottom) / 2,
        )
    }

    fn press(&self, item: PanelItem, panel: HWND) {
        let (x, y) = self.button_center(item, panel);
        self.click_at(x, y, Some(panel));
    }

    /// Opens the panel from the harness window as the foreground window.
    fn open_panel(&self) -> HWND {
        self.focus_harness();
        self.panel.open();
        self.wait_open()
    }

    fn finish(self) {
        self.panel.close();
        wait_until(3000, || windows_of_class(PANEL_CLASS).is_empty());
        let (x, y) = self.cursor;
        // SAFETY: puts the cursor back where it was.
        let _ = unsafe { SetCursorPos(x, y) };
        let rig_cursor = self.cursor;
        drop(self.panel);
        drop(self.harness);
        disarm();
        assert!(
            windows_of_class(PANEL_CLASS).is_empty() && windows_of_class(HARNESS_CLASS).is_empty(),
            "a window of the test is left"
        );
        assert!(!program_running(), "a test program is left");
        let _ = rig_cursor;
    }
}

fn wait_visible(window: isize) -> bool {
    // SAFETY: a read of a window of this process.
    unsafe { IsWindowVisible(hwnd(window)) }.as_bool()
}

fn settings() -> PanelSettings {
    PanelSettings {
        enabled: true,
        display: String::new(),
        hotkey: "Ctrl+Alt+Shift+F11".to_owned(),
        screenshot_dir: String::new(),
        appearance: Default::default(),
    }
}

fn client_size(h: HWND) -> (i32, i32) {
    let mut r = RECT::default();
    // SAFETY: valid out pointer.
    let _ = unsafe { GetClientRect(h, &mut r) };
    (r.right - r.left, r.bottom - r.top)
}

fn ex_style(h: HWND) -> u32 {
    // SAFETY: a read.
    unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 }
}

fn fresh_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("dw-panel-e2e-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

// ---- cases ----------------------------------------------------------------

/// Dock position, display choice, focus and closing.
#[test]
#[ignore]
fn e2e_panel_dock_focus_and_close() {
    let rig = Rig::new("dock", settings(), Vec::new());
    let work = rig.primary.work;

    // opens from the tray path (toggle) inside the work area of the primary display
    rig.focus_harness();
    rig.panel.toggle();
    let panel = rig.wait_open();
    let info = rig.panel.info();
    let rect = outer_rect(panel);
    let body = info.rect.expect("expected rectangle");
    let expected = surface_rect(body, info.dpi);
    eprintln!(
        "panel {} expected {} work {}",
        rect_str(rect),
        rect_str(expected),
        rect_str(work)
    );
    assert!(
        near(rect, expected, 1),
        "panel is not at its dock rectangle"
    );
    assert!(inside(body, work), "panel body is outside the work area");
    assert_eq!(
        info.display, rig.primary.name,
        "default dock is the primary display"
    );
    let view = Model::new().view(&rig.groups, false);
    let l = layout(&view, rig.primary.dpi);
    let m = surface_margin(rig.primary.dpi);
    assert_eq!(
        client_size(panel),
        (l.width + 2 * m, l.height + 2 * m),
        "client size equals the layout and its shadow margin"
    );
    let style = ex_style(panel);
    assert!(style & WS_EX_TOPMOST.0 != 0 && style & WS_EX_TOOLWINDOW.0 != 0);
    assert_eq!(class_of(panel), PANEL_CLASS);
    // the panel is the foreground window: no other window took it
    // SAFETY: a read.
    assert_eq!(
        unsafe { GetForegroundWindow() },
        panel,
        "panel has the foreground"
    );

    // Esc closes it (posted to the panel window), foreground stays with this process
    // SAFETY: posts a key message to the panel window of this process.
    unsafe {
        let _ = PostMessageW(
            Some(panel),
            WM_KEYDOWN,
            WPARAM(VK_ESCAPE.0 as usize),
            LPARAM(0),
        );
    }
    assert_eq!(rig.wait_closed(), Some(CloseReason::Escape));
    // SAFETY: a read.
    assert!(
        !unsafe { IsWindow(Some(panel)) }.as_bool(),
        "window is gone after Esc"
    );
    assert!(
        wait_until(2000, foreground_owned),
        "foreground went to a window of another process after the panel closed"
    );
    eprintln!("PASS dock inside work area, foreground is the panel, Esc closes");

    // an explicit display name and a missing one
    let mut named = rig.settings.clone();
    named.display = rig.primary.name.clone();
    rig.panel.apply(named, rig.groups.clone());
    rig.focus_harness();
    rig.panel.open();
    let panel = rig.wait_open();
    assert_eq!(rig.panel.info().display, rig.primary.name);
    let _ = panel;
    assert!(inside(rig.panel.info().rect.expect("body"), work));
    rig.panel.close();
    rig.wait_closed();
    let mut missing = rig.settings.clone();
    missing.display = "\\\\.\\DISPLAY99".to_owned();
    rig.panel.apply(missing, rig.groups.clone());
    rig.focus_harness();
    rig.panel.open();
    let panel = rig.wait_open();
    assert_eq!(
        rig.panel.info().display,
        rig.primary.name,
        "missing display falls back"
    );
    let _ = panel;
    assert!(inside(rig.panel.info().rect.expect("body"), work));
    eprintln!("PASS explicit and missing display (fallback to primary)");

    // another window of this process takes the foreground: the panel closes
    // SAFETY: our own harness window.
    unsafe {
        let _ = SetForegroundWindow(rig.harness.h());
    }
    assert_eq!(rig.wait_closed(), Some(CloseReason::FocusLost));
    eprintln!("PASS focus loss closes the panel");

    // a real click outside the panel (on the harness window) closes it
    rig.panel.apply(rig.settings.clone(), rig.groups.clone());
    let panel = rig.open_panel();
    let outside = outer_rect(rig.harness.h());
    assert!(!inside(
        PxRect::from_size(
            (outside.left + outside.right) / 2,
            (outside.top + outside.bottom) / 2,
            1,
            1
        ),
        outer_rect(panel)
    ));
    let (cx, cy) = (
        (outside.left + outside.right) / 2,
        (outside.top + outside.bottom) / 2,
    );
    rig.click_at(cx, cy, Some(rig.harness.h()));
    let reason = rig.wait_closed();
    assert!(
        matches!(
            reason,
            Some(CloseReason::FocusLost | CloseReason::ClickOutside)
        ),
        "click outside closed with {reason:?}"
    );
    eprintln!("PASS click outside closes the panel ({reason:?})");

    // toggle closes an open panel
    rig.focus_harness();
    rig.panel.toggle();
    rig.wait_open();
    rig.panel.toggle();
    rig.wait_closed();
    eprintln!("PASS toggle opens and closes");
    rig.finish();
}

fn test_group(primary: &DisplayInfo, title: &str) -> Group {
    let work = primary.work;
    let frame = PxRect::from_size(work.left + 500, work.top + 80, 420, 300);
    let entry = Entry {
        exe_path: program_path().to_string_lossy().into_owned(),
        args: vec!["--title".to_owned(), title.to_owned()],
        show_state: ShowState::Normal,
        dpi: primary.dpi,
        display: DisplayKey::of(0, primary),
        rect: RelRect::relative_to(frame, work),
    };
    let mut groups = Vec::new();
    let id = add_group(&mut groups, "Panel test group", vec![entry]);
    groups.into_iter().find(|g| g.id == id).unwrap()
}

fn test_windows(platform: &dyn Platform) -> Vec<WindowInfo> {
    let program = program_path();
    platform
        .top_level_windows(false)
        .expect("window list")
        .into_iter()
        .filter(|w| {
            w.exe_path.as_ref().is_some_and(|p| {
                p.to_string_lossy()
                    .eq_ignore_ascii_case(&program.to_string_lossy())
            })
        })
        .collect()
}

/// Every button, pressed with the real mouse on the panel only.
#[test]
#[ignore]
fn e2e_panel_every_button() {
    let title = format!("dw-panel-e2e-{}", std::process::id());
    let probe = displaywise_platform::current();
    let primary = probe
        .displays()
        .unwrap()
        .into_iter()
        .find(|d| d.primary)
        .unwrap();
    let group = test_group(&primary, &title);
    let rig = Rig::new("buttons", settings(), vec![group.clone()]);
    rig.platform.set_mic(Some(false));
    let panel = rig.open_panel();

    rig.press(PanelItem::ShowDesktop, panel);
    assert!(wait_until(2000, || rig.platform.calls() == ["show_desktop"]));
    eprintln!("PASS show desktop button");

    rig.press(PanelItem::Mic, panel);
    assert!(wait_until(2000, || rig.platform.mic() == Some(true)));
    rig.press(PanelItem::Mic, panel);
    assert!(wait_until(2000, || rig.platform.mic() == Some(false)));
    eprintln!("PASS mic button toggles twice (faked microphone)");

    rig.press(PanelItem::Record, panel);
    assert!(wait_until(2000, || rig
        .platform
        .calls()
        .last()
        .is_some_and(|c| c == "recorder")));
    eprintln!("PASS record button");

    for mode in ProjectionMode::ALL {
        rig.press(PanelItem::Projection(mode), panel);
        let want = format!("projection:{}", mode.label());
        assert!(
            wait_until(2000, || rig.platform.calls().last() == Some(&want)),
            "projection {mode:?}"
        );
    }
    eprintln!("PASS four projection buttons (faked, no mode was changed)");

    rig.press(PanelItem::Screenshot, panel);
    let want = format!("screenshot:{}x{}", rig.primary.width, rig.primary.height);
    assert!(
        wait_until(3000, || rig.platform.calls().contains(&want)),
        "screenshot of the whole display, calls {:?}",
        rig.platform.calls()
    );
    // the panel comes back after stepping aside
    assert!(
        wait_until(3000, || wait_visible(rig.panel.info().window)),
        "panel back"
    );
    assert!(rig.panel.info().open);
    eprintln!("PASS screenshot button (faked capture of {want})");

    // the group button starts the test program and places its window
    rig.press(PanelItem::Group(group.id), panel);
    let placed = wait_until(10_000, || {
        rig.runner
            .snapshot()
            .is_some_and(|r| r.done && r.results == [Some(EntryResult::Placed)])
    });
    assert!(placed, "group result {:?}", rig.runner.snapshot());
    let windows = test_windows(rig.platform.as_ref());
    assert_eq!(windows.len(), 1, "one test window");
    eprintln!("PASS group button launched and placed the test window");
    for w in windows {
        // SAFETY: closes the window of the test program started above.
        unsafe {
            let _ = PostMessageW(Some(hwnd(w.id)), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
    assert!(
        wait_until(5000, || !program_running()),
        "test program ended"
    );
    rig.finish();
}

/// The microphone with the real device, restored in a guard.
#[test]
#[ignore]
fn e2e_panel_mic_round_trip() {
    let probe = displaywise_platform::current();
    let (guard, original) = MicGuard::arm(probe.as_ref());
    let Some(original) = original else {
        eprintln!("SKIP mic round trip: no capture device on this computer");
        return;
    };
    eprintln!("MIC original muted={original}");
    let rig = Rig::new("mic", settings(), Vec::new());
    rig.platform.use_real_mic();
    let panel = rig.open_panel();
    rig.press(PanelItem::Mic, panel);
    assert!(
        wait_until(3000, || probe.mic_muted().ok() == Some(!original)),
        "the real state did not flip"
    );
    eprintln!("flipped: muted={}", !original);
    rig.press(PanelItem::Mic, panel);
    assert!(
        wait_until(3000, || probe.mic_muted().ok() == Some(original)),
        "the real state did not return"
    );
    rig.finish();
    drop(guard);
    let final_state = probe.mic_muted().expect("mic readable");
    eprintln!("MIC final muted={final_state}");
    assert_eq!(final_state, original, "microphone state restored");
}

/// The guard and the timeout path restore the real microphone after a panic
/// and after a simulated timeout.
#[test]
#[ignore]
fn e2e_panel_mic_guard_restores_on_failure_paths() {
    arm();
    let probe = displaywise_platform::current();
    let Some(original) = ({
        let (guard, original) = MicGuard::arm(probe.as_ref());
        drop(guard);
        original
    }) else {
        eprintln!("SKIP mic guard: no capture device on this computer");
        disarm();
        return;
    };
    // panic path: the guard restores while the stack unwinds
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let (_guard, _) = MicGuard::arm(probe.as_ref());
        probe.set_mic_muted(!original).unwrap();
        panic!("simulated failure");
    }));
    assert!(result.is_err());
    assert_eq!(
        probe.mic_muted().unwrap(),
        original,
        "restored after a panic"
    );
    // timeout path: the function the watchdog calls before it ends the process
    MIC_ORIGINAL.store(i8::from(original), Ordering::SeqCst);
    probe.set_mic_muted(!original).unwrap();
    restore_mic("simulated timeout");
    MIC_ORIGINAL.store(-1, Ordering::SeqCst);
    assert_eq!(
        probe.mic_muted().unwrap(),
        original,
        "restored by the timeout path"
    );
    eprintln!("PASS mic restored after panic and after the timeout path (muted={original})");
    disarm();
}
/// A real screenshot into a temporary folder, checked and deleted.
#[test]
#[ignore]
fn e2e_panel_screenshot_file() {
    let dir = fresh_dir("shot");
    let mut s = settings();
    s.screenshot_dir = dir.to_string_lossy().into_owned();
    let rig = Rig::new("screenshot", s, Vec::new());
    rig.platform.use_real_screenshot();
    let panel = rig.open_panel();
    rig.press(PanelItem::Screenshot, panel);
    let found = wait_until(8000, || {
        std::fs::read_dir(&dir)
            .map(|d| d.flatten().count() == 1)
            .unwrap_or(false)
    });
    assert!(found, "no screenshot file appeared");
    let file = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .next()
        .unwrap()
        .path();
    let name = file.file_name().unwrap().to_string_lossy().into_owned();
    let size = std::fs::metadata(&file).unwrap().len();
    // only the first bytes are read; the picture is never opened
    let mut head = [0u8; 8];
    {
        use std::io::Read;
        std::fs::File::open(&file)
            .unwrap()
            .read_exact(&mut head)
            .unwrap();
    }
    eprintln!("screenshot file name {name}, {size} bytes");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!dir.exists(), "temporary folder deleted");
    assert!(size > 0);
    assert_eq!(
        head,
        displaywise_platform::capture::PNG_SIGNATURE,
        "PNG header"
    );
    assert!(name.starts_with("DisplayWise-") && name.ends_with(".png"));
    rig.finish();
}

/// Hotkey registration in the system, without sending any key.
#[test]
#[ignore]
fn e2e_panel_hotkey_registration() {
    let rig = Rig::new("hotkey", settings(), Vec::new());
    thread::sleep(Duration::from_millis(300));
    assert_eq!(
        rig.panel.info().hotkey_status,
        "",
        "first registration works"
    );
    // a second panel asking for the same combination is refused by the system
    let second_runner = GroupRunner::new(rig.platform.clone(), || {});
    let second = PanelHandle::spawn(
        rig.platform.clone(),
        second_runner,
        rig.settings.clone(),
        Vec::new(),
    );
    assert!(
        wait_until(3000, || second.info().hotkey_status.contains("taken")),
        "second registration status: {:?}",
        second.info().hotkey_status
    );
    eprintln!("second registration: {}", second.info().hotkey_status);
    let mut other = rig.settings.clone();
    other.hotkey = "Ctrl+Alt+Shift+F12".to_owned();
    second.apply(other, Vec::new());
    assert!(wait_until(3000, || second.info().hotkey_status.is_empty()));
    let mut bad = rig.settings.clone();
    bad.hotkey = "Ctrl+".to_owned();
    second.apply(bad, Vec::new());
    assert!(wait_until(3000, || second
        .info()
        .hotkey_status
        .contains("not set")));
    drop(second);
    // released on exit: a new panel can take the combination again
    let third = PanelHandle::spawn(
        rig.platform.clone(),
        GroupRunner::new(rig.platform.clone(), || {}),
        PanelSettings {
            hotkey: "Ctrl+Alt+Shift+F12".to_owned(),
            ..rig.settings.clone()
        },
        Vec::new(),
    );
    thread::sleep(Duration::from_millis(400));
    assert_eq!(third.info().hotkey_status, "");
    drop(third);
    eprintln!("PASS hotkey registered, refused when taken, released on exit");
    rig.finish();
}

const _: () = assert!(CASE_SECONDS <= 30);
