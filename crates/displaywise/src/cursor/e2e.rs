//! End-to-end tests of the cursor tools on the real desktop (Windows only, all
//! `#[ignore]`).
//!
//! Run with:
//! `cargo test -p displaywise cursor::e2e -- --ignored --test-threads=1 --nocapture`
//!
//! Two groups of cases:
//!
//! - `ring_*` and `shake_*` need no permission beyond the usual: windows of
//!   this test, and the cursor moved with `SetCursorPos` only to points inside
//!   a harness window of this process (each point is checked before it is
//!   used; a point outside ends the run). Nothing is clipped.
//! - `lock_*` clip the real cursor, which is a system wide effect, and move it
//!   toward the outside of the harness window to prove the clip holds. They do
//!   nothing unless the environment variable `DISPLAYWISE_E2E_LOCK` is `yes`.
//!   The clip is held for at most 5 s per case. It is released by (in order):
//!   the end of the case, a guard that runs when the case panics or fails, a
//!   panic hook, and a watchdog thread that calls `ClipCursor(NULL)` after 5 s
//!   whatever the case is doing. The end of every case reads the clip back with
//!   `GetClipCursor` and compares it with the virtual desktop.
//!
//! Hard timeout per case: 30 s, which also releases the clip.

use super::controller::CursorHandle;
use super::CursorSettings;
use displaywise_platform::cursor_lock::LockInput;
use displaywise_platform::geometry::PxRect;
use displaywise_platform::windows_cursor::{self, ClipGuard};
use displaywise_platform::{
    DisplayInfo, DragEvent, DragWatch, Platform, ProjectionMode, Result, WindowId, WindowInfo,
};
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Once, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetDC, GetPixel, ReleaseDC};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{GetCurrentProcessId, GetCurrentThreadId};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, EnumWindows, GetClassNameW,
    GetCursorPos, GetMessageW, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId,
    PostThreadMessageW, RegisterClassExW, SetCursorPos, ShowWindow, TranslateMessage,
    WindowFromPoint, GWL_EXSTYLE, MSG, SW_SHOW, WM_QUIT, WNDCLASSEXW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_OVERLAPPEDWINDOW,
    WS_POPUP,
};

const CASE_SECONDS: u64 = 30;
const CLIP_SECONDS: u64 = 5;
const HIGHLIGHT_CLASS: &str = "DisplayWiseHighlight";
const HARNESS_CLASS: &str = "DwCursorE2eHarness";
const LOCK_ENV: &str = "DISPLAYWISE_E2E_LOCK";

static START: OnceLock<Instant> = OnceLock::new();
static DEADLINE_MS: AtomicU64 = AtomicU64::new(0);
static CLIP_DEADLINE_MS: AtomicU64 = AtomicU64::new(0);

fn now_ms() -> u64 {
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// Starts the watchdogs once: the case timeout and the clip timeout.
fn arm() {
    static WATCHDOG: Once = Once::new();
    DEADLINE_MS.store(now_ms() + CASE_SECONDS * 1000, Ordering::SeqCst);
    WATCHDOG.call_once(|| {
        windows_cursor::install_panic_release();
        thread::spawn(|| loop {
            thread::sleep(Duration::from_millis(50));
            let clip_deadline = CLIP_DEADLINE_MS.load(Ordering::SeqCst);
            if clip_deadline != 0 && now_ms() > clip_deadline {
                eprintln!("E2E WATCHDOG clip held for more than {CLIP_SECONDS} s: released");
                let _ = windows_cursor::set_clip(None);
                CLIP_DEADLINE_MS.store(0, Ordering::SeqCst);
            }
            let deadline = DEADLINE_MS.load(Ordering::SeqCst);
            if deadline != 0 && now_ms() > deadline {
                eprintln!("E2E ABORT hard timeout of {CASE_SECONDS} s");
                let _ = windows_cursor::set_clip(None);
                std::process::exit(3);
            }
        });
    });
}

fn disarm() {
    DEADLINE_MS.store(0, Ordering::SeqCst);
    CLIP_DEADLINE_MS.store(0, Ordering::SeqCst);
}

/// Called when the clip is about to be set: the watchdog releases it after
/// [`CLIP_SECONDS`] whatever happens.
fn arm_clip() {
    CLIP_DEADLINE_MS.store(now_ms() + CLIP_SECONDS * 1000, Ordering::SeqCst);
}

/// Stops the run: used when a safety rule is violated.
fn abort(why: &str) -> ! {
    eprintln!("E2E ABORT {why}");
    let _ = windows_cursor::set_clip(None);
    std::process::exit(4);
}

fn rect_of(r: RECT) -> PxRect {
    PxRect {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    }
}

fn rect_str(r: PxRect) -> String {
    format!("{},{} {}x{}", r.left, r.top, r.width(), r.height())
}

fn hwnd(value: isize) -> HWND {
    HWND(value as *mut c_void)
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

fn outer_rect(h: HWND) -> PxRect {
    let mut r = RECT::default();
    // SAFETY: valid out pointer.
    let _ = unsafe { GetWindowRect(h, &mut r) };
    rect_of(r)
}

fn cursor() -> (i32, i32) {
    let mut p = POINT::default();
    // SAFETY: valid out pointer; a read.
    let _ = unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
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
        thread::sleep(Duration::from_millis(10));
    }
}

fn ex_style(h: HWND) -> u32 {
    // SAFETY: a read.
    unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 }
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

/// A window of this test: borderless or framed, topmost, with its own loop.
struct Harness {
    hwnd: isize,
    tid: u32,
    join: Option<JoinHandle<()>>,
}

unsafe extern "system" fn harness_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    DefWindowProcW(h, m, w, l)
}

impl Harness {
    fn open(area: PxRect, borderless: bool) -> Harness {
        let (tx, rx) = channel();
        let join = thread::spawn(move || {
            // SAFETY: creates, shows and pumps a window owned by this thread.
            unsafe {
                let hi = GetModuleHandleW(None).expect("module handle");
                let class = w!("DwCursorE2eHarness");
                let wc = WNDCLASSEXW {
                    cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                    lpfnWndProc: Some(harness_proc),
                    hInstance: hi.into(),
                    lpszClassName: class,
                    ..Default::default()
                };
                RegisterClassExW(&wc);
                let style = if borderless {
                    WS_POPUP
                } else {
                    WS_OVERLAPPEDWINDOW
                };
                let h = CreateWindowExW(
                    WS_EX_TOPMOST,
                    class,
                    w!("DisplayWise cursor test harness"),
                    style,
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

    fn rect(&self) -> PxRect {
        outer_rect(self.h())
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

fn primary_display(platform: &dyn Platform) -> DisplayInfo {
    let displays = platform.displays().expect("displays");
    displays
        .iter()
        .find(|d| d.primary)
        .unwrap_or(&displays[0])
        .clone()
}

/// Moves the cursor to a point after checking that the point lies inside the
/// harness window and that a window of this process is under it. Any other
/// point ends the run.
fn move_inside(harness: &Harness, x: i32, y: i32) {
    let r = harness.rect();
    if !(x > r.left + 4 && x < r.right - 4 && y > r.top + 4 && y < r.bottom - 4) {
        abort(&format!("point {x},{y} is outside the harness window"));
    }
    // SAFETY: a read.
    let under = unsafe { WindowFromPoint(POINT { x, y }) };
    if !owned(under) {
        abort(&format!(
            "window under {x},{y} is not ours (class {})",
            class_of(under)
        ));
    }
    // SAFETY: moves the cursor to the point checked above.
    let _ = unsafe { SetCursorPos(x, y) };
}

fn triangle(seconds: f64, hz: f64, amplitude: f64) -> f64 {
    let phase = (seconds * hz).fract();
    let v = if phase < 0.5 {
        phase * 4.0 - 1.0
    } else {
        3.0 - phase * 4.0
    };
    v * amplitude
}

/// Plays a path of the cursor inside the harness window: one move per 16 ms.
fn play(harness: &Harness, duration_ms: u64, path: impl Fn(f64) -> (f64, f64)) {
    let start = Instant::now();
    loop {
        let t = start.elapsed();
        if t.as_millis() as u64 > duration_ms {
            break;
        }
        let (x, y) = path(t.as_secs_f64());
        move_inside(harness, x as i32, y as i32);
        thread::sleep(Duration::from_millis(16));
    }
}

fn settings(lock: bool, shake: bool, sensitivity: u32) -> CursorSettings {
    CursorSettings {
        lock_enabled: lock,
        // a combination nobody uses; the hotkey is registered but never pressed
        hotkey: "Ctrl+Alt+Shift+F10".to_owned(),
        shake_enabled: shake,
        shake_sensitivity: sensitivity,
    }
}

fn assert_unclipped(context: &str) {
    let platform = displaywise_platform::current();
    let clip = platform.cursor_clip().expect("GetClipCursor");
    let desktop = platform.virtual_desktop().expect("virtual desktop");
    eprintln!(
        "CLIP READBACK ({context}): clip {} desktop {}",
        rect_str(clip),
        rect_str(desktop)
    );
    assert_eq!(clip, desktop, "{context}: a clip is left behind");
    assert!(
        !windows_cursor::is_held(),
        "{context}: the guard flag is set"
    );
}

fn finish_case(harness: Harness) {
    drop(harness);
    disarm();
    assert!(
        windows_of_class(HARNESS_CLASS).is_empty() && windows_of_class(HIGHLIGHT_CLASS).is_empty(),
        "a window of the test is left"
    );
}

/// A copy of a screen region, taken in one call, so many pixels can be read
/// from the same moment.
struct Shot {
    left: i32,
    top: i32,
    dc: windows::Win32::Graphics::Gdi::HDC,
    bitmap: windows::Win32::Graphics::Gdi::HBITMAP,
}

impl Shot {
    fn take(area: PxRect) -> Shot {
        use windows::Win32::Graphics::Gdi::{
            BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, SelectObject, CAPTUREBLT, SRCCOPY,
        };
        // SAFETY: copies the screen into a memory bitmap that this value owns.
        unsafe {
            let screen = GetDC(None);
            let dc = CreateCompatibleDC(Some(screen));
            let bitmap = CreateCompatibleBitmap(screen, area.width(), area.height());
            SelectObject(dc, bitmap.into());
            let _ = BitBlt(
                dc,
                0,
                0,
                area.width(),
                area.height(),
                Some(screen),
                area.left,
                area.top,
                SRCCOPY | CAPTUREBLT,
            );
            ReleaseDC(None, screen);
            Shot {
                left: area.left,
                top: area.top,
                dc,
                bitmap,
            }
        }
    }

    /// Colour of a screen pixel inside the region.
    fn pixel(&self, x: i32, y: i32) -> u32 {
        // SAFETY: reads one pixel of the memory bitmap.
        unsafe { GetPixel(self.dc, x - self.left, y - self.top).0 }
    }
}

impl Drop for Shot {
    fn drop(&mut self) {
        use windows::Win32::Graphics::Gdi::{DeleteDC, DeleteObject};
        // SAFETY: frees what `take` created.
        unsafe {
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bitmap.into());
        }
    }
}

// ---------------------------------------------------------------------------
// ring and shake: no clip

#[test]
#[ignore = "shows a real window on the desktop"]
fn ring_is_a_click_through_window_that_is_transparent_outside_the_ring_and_goes_away() {
    arm();
    let platform = displaywise_platform::current();
    let _ = platform.init_process();
    let display = primary_display(platform.as_ref());
    let area = PxRect::from_size(display.x, display.y, display.width, display.height);
    let centre = (display.x + 700, display.y + 500);
    eprintln!("CASE ring: display {} dpi {}", rect_str(area), display.dpi);
    assert!(windows_of_class(HIGHLIGHT_CLASS).is_empty());

    // the part of the desktop under the ring, before it appears
    let region = PxRect::from_size(centre.0 - 160, centre.1 - 160, 320, 320);
    let radius = displaywise_platform::shake::ring_frame(40, display.dpi)
        .expect("frame")
        .radius;
    let outside = [
        (-120, -120),
        (120, -120),
        (-120, 120),
        (120, 120),
        (0, -110),
    ];
    let shot = Shot::take(region);
    let outside_before: Vec<u32> = outside
        .iter()
        .map(|(dx, dy)| shot.pixel(centre.0 + dx, centre.1 + dy))
        .collect();
    let strip: Vec<i32> = (10..radius + 25).collect();
    let on_ring_before: Vec<u32> = strip
        .iter()
        .map(|dx| shot.pixel(centre.0 + dx, centre.1))
        .collect();
    drop(shot);

    platform
        .show_cursor_highlight(centre, area, display.dpi)
        .expect("start the ring");
    assert!(
        wait_until(1000, || !windows_of_class(HIGHLIGHT_CLASS).is_empty()),
        "the ring window did not appear"
    );
    let ring = windows_of_class(HIGHLIGHT_CLASS)[0];
    // a ring of one run, seen while it is young
    let style = ex_style(ring);
    for (flag, name) in [
        (WS_EX_LAYERED.0, "layered"),
        (WS_EX_TRANSPARENT.0, "click-through"),
        (WS_EX_TOPMOST.0, "top-most"),
        (WS_EX_NOACTIVATE.0, "no activation"),
        (WS_EX_TOOLWINDOW.0, "no taskbar entry"),
    ] {
        assert!(style & flag != 0, "the ring window is not {name}");
    }
    let rect = outer_rect(ring);
    eprintln!("RING window {}", rect_str(rect));
    assert!(
        rect.left >= area.left
            && rect.top >= area.top
            && rect.right <= area.right
            && rect.bottom <= area.bottom,
        "the ring window leaves the display"
    );
    assert_eq!(
        ((rect.left + rect.right) / 2, (rect.top + rect.bottom) / 2),
        centre,
        "the ring window is not centred on the cursor"
    );
    // sample the desktop under the ring for as long as the ring is up; the ring
    // sweeps inwards, so the pixels that differ from the picture without the
    // ring move along the strip, while the pixels outside the ring never change
    let mut ring_pixels = std::collections::BTreeSet::new();
    let mut outside_changed = 0;
    let mut rounds = 0;
    while !windows_of_class(HIGHLIGHT_CLASS).is_empty() && rounds < 400 {
        rounds += 1;
        let shot = Shot::take(region);
        for (i, dx) in strip.iter().enumerate() {
            if shot.pixel(centre.0 + dx, centre.1) != on_ring_before[i] {
                ring_pixels.insert(*dx);
            }
        }
        for (i, (dx, dy)) in outside.iter().enumerate() {
            if shot.pixel(centre.0 + dx, centre.1 + dy) != outside_before[i] {
                outside_changed += 1;
            }
        }
    }
    assert!(
        wait_until(2000, || windows_of_class(HIGHLIGHT_CLASS).is_empty()),
        "the ring window did not go away"
    );
    let shot = Shot::take(region);
    let outside_after: Vec<u32> = outside
        .iter()
        .map(|(dx, dy)| shot.pixel(centre.0 + dx, centre.1 + dy))
        .collect();
    let strip_after: Vec<u32> = strip
        .iter()
        .map(|dx| shot.pixel(centre.0 + dx, centre.1))
        .collect();
    drop(shot);
    eprintln!(
        "PIXELS {rounds} rounds; {} strip positions showed the ring (first {:?}, last {:?}); {outside_changed} outside samples changed; picture restored: {}",
        ring_pixels.len(),
        ring_pixels.first(),
        ring_pixels.last(),
        outside_after == outside_before && strip_after == on_ring_before
    );
    assert_eq!(
        outside_changed, 0,
        "the ring window is not transparent outside the ring"
    );
    assert!(
        ring_pixels.len() >= 10,
        "the ring was not seen sweeping along the strip"
    );
    assert_eq!(
        (outside_after, strip_after),
        (outside_before, on_ring_before),
        "the picture did not come back after the ring"
    );
    disarm();
    assert!(windows_of_class(HIGHLIGHT_CLASS).is_empty());
}

/// One case with a harness window and a running cursor tool with the shake on.
struct ShakeRig {
    harness: Harness,
    handle: CursorHandle,
    centre: (f64, f64),
    swing: f64,
    area: PxRect,
}

impl ShakeRig {
    fn new(case: &str, shake_enabled: bool, sensitivity: u32) -> ShakeRig {
        arm();
        let platform = displaywise_platform::current();
        let _ = platform.init_process();
        let display = primary_display(platform.as_ref());
        assert!(windows_of_class(HIGHLIGHT_CLASS).is_empty());
        let area = PxRect::from_size(display.x, display.y, display.width, display.height);
        // a window of 900x600 pixels in the middle of the work area
        let w = 900.min(display.work.width() - 80);
        let h = 600.min(display.work.height() - 80);
        let rect = PxRect::from_size(
            display.work.left + (display.work.width() - w) / 2,
            display.work.top + (display.work.height() - h) / 2,
            w as u32,
            h as u32,
        );
        let harness = Harness::open(rect, false);
        let handle = CursorHandle::spawn(
            Arc::from(displaywise_platform::current()),
            settings(false, shake_enabled, sensitivity),
            || {},
        );
        let r = harness.rect();
        eprintln!(
            "CASE {case}: display {} dpi {} harness {}",
            rect_str(area),
            display.dpi,
            rect_str(r)
        );
        ShakeRig {
            centre: (
                f64::from(r.left + r.right) / 2.0,
                f64::from(r.top + r.bottom) / 2.0,
            ),
            swing: f64::from((r.width() - 120).min(500)) / 2.0,
            harness,
            handle,
            area,
        }
    }

    fn rings(&self) -> u32 {
        self.handle.info().highlights
    }

    fn finish(self) {
        drop(self.handle);
        finish_case(self.harness);
    }
}

#[test]
#[ignore = "moves the cursor inside a window of this test"]
fn shake_inside_the_harness_window_shows_one_ring_on_the_display_of_the_cursor() {
    let rig = ShakeRig::new("shake", true, 5);
    let (cx, cy) = rig.centre;
    let swing = rig.swing;
    play(&rig.harness, 150, |_| (cx, cy));
    assert_eq!(rig.rings(), 0);
    // watch for ring windows while the shake runs
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let seen: Arc<std::sync::Mutex<Vec<(PxRect, u32)>>> = Arc::default();
    let watcher = {
        let (stop, seen) = (Arc::clone(&stop), Arc::clone(&seen));
        thread::spawn(move || {
            while !stop.load(Ordering::SeqCst) {
                for ring in windows_of_class(HIGHLIGHT_CLASS) {
                    seen.lock()
                        .unwrap()
                        .push((outer_rect(ring), ex_style(ring)));
                }
                thread::sleep(Duration::from_millis(8));
            }
        })
    };
    play(&rig.harness, 900, |t| (cx + triangle(t, 6.0, swing), cy));
    assert!(
        wait_until(2000, || rig.rings() >= 1),
        "no ring after a shake"
    );
    assert!(
        wait_until(2000, || windows_of_class(HIGHLIGHT_CLASS).is_empty()),
        "the ring did not go away"
    );
    stop.store(true, Ordering::SeqCst);
    let _ = watcher.join();
    let seen = seen.lock().unwrap().clone();
    assert!(!seen.is_empty(), "the ring window was never seen");
    let (r, style) = seen[0];
    eprintln!(
        "RING window {} on display {} (seen {} times, first style {style:#x})",
        rect_str(r),
        rect_str(rig.area),
        seen.len()
    );
    assert!(
        seen.iter().all(|(r, _)| r.left >= rig.area.left
            && r.top >= rig.area.top
            && r.right <= rig.area.right
            && r.bottom <= rig.area.bottom),
        "the ring is not on the display of the cursor"
    );
    let cursor_at = cursor();
    assert!(
        rig.area.contains(cursor_at.0, cursor_at.1),
        "the cursor is not on the display of the ring"
    );
    assert!(
        seen.iter().all(|(r, _)| {
            let h = rig.harness.rect();
            // the ring is centred on the cursor, which stayed inside the harness window
            let (mx, my) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
            mx >= h.left && mx < h.right && my >= h.top && my < h.bottom
        }),
        "the ring is not around the cursor"
    ); // a long shake inside the cooldown shows no second ring at once
    assert_eq!(rig.rings(), 1, "more than one ring for one shake");
    rig.finish();
}

#[test]
#[ignore = "moves the cursor inside a window of this test"]
fn slow_lines_circles_and_a_stationary_cursor_show_no_ring() {
    let rig = ShakeRig::new("no ring", true, 5);
    let (cx, cy) = rig.centre;
    let swing = rig.swing;
    // slow back and forth, one swing in 1.4 s
    play(&rig.harness, 3000, |t| (cx + triangle(t, 0.7, swing), cy));
    // a straight line across the window
    play(&rig.harness, 1000, |t| {
        (cx - swing + t.min(1.0) * 2.0 * swing, cy)
    });
    // a circle, three turns per second
    play(&rig.harness, 1500, |t| {
        let a = t * 3.0 * std::f64::consts::TAU;
        (cx + swing * 0.6 * a.cos(), cy + swing * 0.6 * a.sin())
    });
    // not moving
    play(&rig.harness, 1000, |_| (cx, cy));
    assert_eq!(rig.rings(), 0, "a ring for a movement that is no shake");
    assert!(windows_of_class(HIGHLIGHT_CLASS).is_empty());
    rig.finish();
}

#[test]
#[ignore = "moves the cursor inside a window of this test"]
fn shake_switched_off_shows_no_ring() {
    let rig = ShakeRig::new("shake off", false, 10);
    let (cx, cy) = rig.centre;
    let swing = rig.swing;
    play(&rig.harness, 1200, |t| (cx + triangle(t, 6.0, swing), cy));
    thread::sleep(Duration::from_millis(200));
    assert_eq!(rig.rings(), 0);
    assert!(windows_of_class(HIGHLIGHT_CLASS).is_empty());
    rig.finish();
}

// ---------------------------------------------------------------------------
// lock: clips the real cursor, runs only with DISPLAYWISE_E2E_LOCK=yes

fn lock_allowed() -> bool {
    let yes = std::env::var(LOCK_ENV).is_ok_and(|v| v == "yes");
    if !yes {
        eprintln!("SKIPPED: set {LOCK_ENV}=yes to run the cases that clip the real cursor");
    }
    yes
}

/// The real platform with a display list in which the primary display is cut
/// to its left half, named "HALF". A one display computer can then show that
/// the cursor cannot leave "its display": the other half is a place the cursor
/// must not reach. The clip calls are real.
struct HalfDisplay {
    inner: Box<dyn Platform>,
    present: std::sync::atomic::AtomicBool,
}

impl HalfDisplay {
    fn new() -> Arc<HalfDisplay> {
        Arc::new(HalfDisplay {
            inner: displaywise_platform::current(),
            present: std::sync::atomic::AtomicBool::new(true),
        })
    }

    fn half(&self) -> PxRect {
        let d = primary_display(self.inner.as_ref());
        PxRect::from_size(d.x, d.y, d.width / 2, d.height)
    }

    /// Makes the display disappear from the list, as a removed display would.
    fn remove(&self) {
        self.present.store(false, Ordering::SeqCst);
    }
}

impl Platform for HalfDisplay {
    fn init_process(&self) -> Result<()> {
        self.inner.init_process()
    }
    fn displays(&self) -> Result<Vec<DisplayInfo>> {
        if !self.present.load(Ordering::SeqCst) {
            return Ok(Vec::new());
        }
        let mut d = primary_display(self.inner.as_ref());
        d.name = "HALF".to_owned();
        d.width /= 2;
        d.work = PxRect {
            right: d.x + d.width as i32,
            ..d.work
        };
        Ok(vec![d])
    }
    fn autostart_enabled(&self) -> Result<bool> {
        Ok(false)
    }
    fn set_autostart(&self, _: bool) -> Result<()> {
        Err(displaywise_platform::PlatformError::Unsupported)
    }
    fn watch_window_drags(&self) -> Result<(DragWatch, Receiver<DragEvent>)> {
        Err(displaywise_platform::PlatformError::Unsupported)
    }
    fn cursor_position(&self) -> Result<(i32, i32)> {
        self.inner.cursor_position()
    }
    fn window_rect(&self, w: WindowId) -> Result<PxRect> {
        self.inner.window_rect(w)
    }
    fn is_maximized(&self, w: WindowId) -> Result<bool> {
        self.inner.is_maximized(w)
    }
    fn place_window(&self, w: WindowId, t: PxRect) -> Result<()> {
        self.inner.place_window(w, t)
    }
    fn maximize_window(&self, w: WindowId) -> Result<()> {
        self.inner.maximize_window(w)
    }
    fn top_level_windows(&self, a: bool) -> Result<Vec<WindowInfo>> {
        self.inner.top_level_windows(a)
    }
    fn launch(&self, e: &Path, a: &[String]) -> Result<u32> {
        self.inner.launch(e, a)
    }
    fn toggle_show_desktop(&self) -> Result<()> {
        Ok(())
    }
    fn mic_muted(&self) -> Result<bool> {
        Err(displaywise_platform::PlatformError::NoDevice)
    }
    fn set_mic_muted(&self, _: bool) -> Result<()> {
        Err(displaywise_platform::PlatformError::NoDevice)
    }
    fn set_projection(&self, _: ProjectionMode) -> Result<()> {
        Ok(())
    }
    fn screenshot(&self, _: PxRect, _: &Path) -> Result<PathBuf> {
        Err(displaywise_platform::PlatformError::Unsupported)
    }
    fn open_screen_recorder(&self) -> Result<()> {
        Ok(())
    }
    fn set_cursor_clip(&self, rect: Option<PxRect>) -> Result<()> {
        if rect.is_some() {
            arm_clip();
        }
        self.inner.set_cursor_clip(rect)
    }
    fn cursor_clip(&self) -> Result<PxRect> {
        self.inner.cursor_clip()
    }
    fn virtual_desktop(&self) -> Result<PxRect> {
        self.inner.virtual_desktop()
    }
    fn show_cursor_highlight(&self, c: (i32, i32), d: PxRect, dpi: u32) -> Result<()> {
        self.inner.show_cursor_highlight(c, d, dpi)
    }
}

/// One lock case: the left half of the primary display is "the display" and a
/// topmost window covers exactly that half, so every point the clip allows is
/// inside a window of this test. A guard releases the clip on every path.
struct LockRig {
    platform: Arc<HalfDisplay>,
    harness: Harness,
    handle: CursorHandle,
    half: PxRect,
    _guard: ClipGuard,
}

impl LockRig {
    fn new(case: &str) -> LockRig {
        arm();
        let platform = HalfDisplay::new();
        let _ = platform.init_process();
        assert_unclipped("before the case");
        let half = platform.half();
        let harness = Harness::open(half, true);
        let guard = ClipGuard::new();
        let handle = CursorHandle::spawn(platform.clone(), settings(true, false, 5), || {});
        eprintln!(
            "CASE {case}: display HALF {} harness {}",
            rect_str(half),
            rect_str(harness.rect())
        );
        let rig = LockRig {
            platform,
            harness,
            handle,
            half,
            _guard: guard,
        };
        // the cursor starts inside the harness window, which is the left half
        let (cx, cy) = rig.inside_point();
        move_inside(&rig.harness, cx, cy);
        rig
    }

    fn inside_point(&self) -> (i32, i32) {
        (
            self.half.left + self.half.width() / 2,
            self.half.top + self.half.height() / 2,
        )
    }

    fn locked(&self) -> bool {
        self.handle.info().locked()
    }

    /// Tries to leave to the right half, to the far right and to the far
    /// bottom right, and returns where the cursor ended.
    fn try_to_leave(&self) -> Vec<(i32, i32)> {
        let d = self.platform.virtual_desktop().expect("desktop");
        let mut ends = Vec::new();
        for (x, y) in [
            (self.half.right + 200, self.half.top + 100),
            (d.right - 5, d.bottom - 5),
            (d.right - 5, d.top + 5),
        ] {
            // The point is outside the harness window on purpose: the clip
            // must pull the cursor back into it. Only this case may do it.
            // SAFETY: moves the cursor; the clip is on, which is what is tested.
            let _ = unsafe { SetCursorPos(x, y) };
            thread::sleep(Duration::from_millis(60));
            ends.push(cursor());
        }
        ends
    }

    fn assert_held(&self) {
        let clip = self.platform.cursor_clip().expect("GetClipCursor");
        assert_eq!(clip, self.half, "the clip is not the display rectangle");
        for (x, y) in self.try_to_leave() {
            assert!(
                x >= self.half.left
                    && x < self.half.right
                    && y >= self.half.top
                    && y < self.half.bottom,
                "the cursor left the locked display: {x},{y}"
            );
        }
    }

    fn finish(self) {
        drop(self.handle);
        assert_unclipped("after the handle ended");
        finish_case(self.harness);
    }
}

#[test]
#[ignore = "clips the real cursor; needs DISPLAYWISE_E2E_LOCK=yes"]
fn lock_holds_the_cursor_on_the_display_and_the_second_toggle_releases() {
    if !lock_allowed() {
        return;
    }
    let rig = LockRig::new("toggle");
    rig.handle.toggle();
    assert!(wait_until(2000, || rig.locked()), "the lock did not start");
    assert_eq!(rig.handle.info().locked_display.as_deref(), Some("HALF"));
    rig.assert_held();
    rig.handle.toggle();
    assert!(wait_until(2000, || !rig.locked()), "the lock did not end");
    assert_unclipped("after the second toggle");
    rig.finish();
}

#[test]
#[ignore = "clips the real cursor; needs DISPLAYWISE_E2E_LOCK=yes"]
fn lock_is_released_by_a_session_lock_and_by_a_session_unlock() {
    if !lock_allowed() {
        return;
    }
    let rig = LockRig::new("session");
    for input in [LockInput::SessionLocked, LockInput::SessionUnlocked] {
        rig.handle.toggle();
        assert!(wait_until(2000, || rig.locked()));
        rig.assert_held();
        rig.handle.input(input);
        assert!(
            wait_until(2000, || !rig.locked()),
            "{input:?} did not release"
        );
        assert_unclipped(&format!("after {input:?}"));
    }
    rig.finish();
}

#[test]
#[ignore = "clips the real cursor; needs DISPLAYWISE_E2E_LOCK=yes"]
fn lock_follows_a_display_change_and_ends_when_the_display_is_gone() {
    if !lock_allowed() {
        return;
    }
    let rig = LockRig::new("display change");
    rig.handle.toggle();
    assert!(wait_until(2000, || rig.locked()));
    // the same display is still there: the clip is set again on it
    rig.handle.input(LockInput::DisplayChange);
    thread::sleep(Duration::from_millis(200));
    assert!(rig.locked());
    rig.assert_held();
    // the display is gone from the list: the lock ends
    rig.platform.remove();
    rig.handle.input(LockInput::DisplayChange);
    assert!(
        wait_until(2000, || !rig.locked()),
        "the lock stayed after its display went away"
    );
    assert_unclipped("after the display went away");
    rig.finish();
}

#[test]
#[ignore = "clips the real cursor; needs DISPLAYWISE_E2E_LOCK=yes"]
fn lock_is_released_when_the_settings_turn_it_off() {
    if !lock_allowed() {
        return;
    }
    let rig = LockRig::new("settings off");
    rig.handle.toggle();
    assert!(wait_until(2000, || rig.locked()));
    rig.handle.apply(settings(false, false, 5));
    assert!(wait_until(2000, || !rig.locked()), "the lock stayed");
    assert_unclipped("after the settings turned the lock off");
    // a toggle with the lock off does nothing
    rig.handle.toggle();
    thread::sleep(Duration::from_millis(200));
    assert!(!rig.locked());
    assert_unclipped("after a toggle with the lock off");
    rig.finish();
}

#[test]
#[ignore = "clips the real cursor; needs DISPLAYWISE_E2E_LOCK=yes"]
fn lock_is_released_when_the_tool_ends_and_by_the_guard_and_by_a_panic() {
    if !lock_allowed() {
        return;
    }
    // the handle ends while locked
    let rig = LockRig::new("exit");
    rig.handle.toggle();
    assert!(wait_until(2000, || rig.locked()));
    rig.assert_held();
    rig.finish();

    // the guard ends while a clip is held; the cursor is inside the left half
    arm();
    let half = HalfDisplay::new().half();
    let harness = Harness::open(half, true);
    let (mx, my) = (half.left + half.width() / 2, half.top + half.height() / 2);
    move_inside(&harness, mx, my);
    {
        let _guard = ClipGuard::new();
        arm_clip();
        windows_cursor::set_clip(Some(half)).expect("clip");
        assert!(windows_cursor::is_held());
    }
    assert_unclipped("after the guard dropped");

    // a thread panics while a clip is held
    let panicked = thread::spawn(move || {
        arm_clip();
        windows_cursor::set_clip(Some(half)).expect("clip");
        panic!("test panic with a clip held");
    })
    .join();
    assert!(panicked.is_err());
    assert_unclipped("after a panic");
    finish_case(harness);
}
