//! End-to-end drag tests on the real desktop (Windows only, all `#[ignore]`).
//!
//! Run with:
//! `cargo test -p displaywise e2e -- --ignored --test-threads=1 --nocapture`
//!
//! Each test creates its own top-level windows, drags them by the title bar
//! with simulated mouse input and runs the real switcher (WinEvent hook,
//! controller thread, drag panel and badges) against them. The only key sent
//! is one Escape, posted to the harness window that is in its move loop. The harness never touches a
//! window it did not create. Safety rules, enforced before every injected
//! input:
//! - the window under the destination point belongs to this process;
//! - once the first click activated the test window, the foreground window
//!   belongs to this process;
//! - the cursor is where the harness put it last;
//! - a hard timeout of 30 s per case.
//!
//! Any violation stops injecting, releases a held button and ends the process.

use super::{SwitcherHandle, SwitcherSettings};
use displaywise_platform::drag::OVERLAY_CLASS;
use displaywise_platform::geometry::{scale_percent, PxRect};
use displaywise_platform::overlay::apps_use_light_theme;
use displaywise_platform::panel_render::{shadow_margin, Theme};
use displaywise_platform::switcher_panel as model;
use displaywise_platform::DisplayInfo;
use std::cell::Cell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::channel;
use std::sync::OnceLock;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use windows::core::{w, BOOL};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::{ClientToScreen, GetDC, GetPixel, ReleaseDC};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{GetCurrentProcessId, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN,
    MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_VIRTUALDESK, MOUSEINPUT, VK_ESCAPE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, EnumWindows, GetClassNameW,
    GetClientRect, GetCursorPos, GetForegroundWindow, GetGUIThreadInfo, GetMessageW,
    GetSystemMetrics, GetWindowLongPtrW, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId,
    IsWindowVisible, IsZoomed, PostMessageW, PostThreadMessageW, RegisterClassExW, SendMessageW,
    SetCursorPos, ShowWindow, TranslateMessage, WindowFromPoint, GUITHREADINFO, GUI_INMOVESIZE,
    GWL_EXSTYLE, HTBOTTOM, HTBOTTOMRIGHT, HTCAPTION, HTLEFT, HTRIGHT, HTTOP, MSG,
    SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SW_MAXIMIZE,
    SW_SHOW, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_NCHITTEST, WM_QUIT, WNDCLASSEXW, WS_CAPTION,
    WS_EX_CLIENTEDGE, WS_EX_DLGMODALFRAME, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_EX_WINDOWEDGE,
    WS_OVERLAPPEDWINDOW, WS_SYSMENU, WS_THICKFRAME,
};

/// Hard limit of one case.
const CASE_SECONDS: u64 = 30;

static START: OnceLock<Instant> = OnceLock::new();
static DEADLINE_MS: AtomicU64 = AtomicU64::new(0);
static BUTTON_DOWN: AtomicBool = AtomicBool::new(false);
static CLICKS: AtomicU32 = AtomicU32::new(0);

fn now_ms() -> u64 {
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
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
                release_if_down();
                std::process::exit(3);
            }
        });
    });
}

fn disarm() {
    DEADLINE_MS.store(0, Ordering::SeqCst);
}

fn send_mouse(
    flags: windows::Win32::UI::Input::KeyboardAndMouse::MOUSE_EVENT_FLAGS,
    x: i32,
    y: i32,
) {
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: x,
                dy: y,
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

/// Balances a button press of this harness that has no release yet.
fn release_if_down() {
    if BUTTON_DOWN.swap(false, Ordering::SeqCst) {
        send_mouse(MOUSEEVENTF_LEFTUP, 0, 0);
    }
}

fn rect_of(r: RECT) -> PxRect {
    PxRect {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    }
}

fn cursor() -> (i32, i32) {
    let mut p = POINT::default();
    // SAFETY: valid out pointer; a read.
    let _ = unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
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

fn window_at(x: i32, y: i32) -> HWND {
    // SAFETY: a read.
    unsafe { WindowFromPoint(POINT { x, y }) }
}

/// Visible frame bounds (without the invisible border).
fn visible_frame(h: HWND) -> PxRect {
    let mut r = RECT::default();
    // SAFETY: buffer and its size match.
    let ok = unsafe {
        DwmGetWindowAttribute(
            h,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut r as *mut RECT as *mut c_void,
            std::mem::size_of::<RECT>() as u32,
        )
    }
    .is_ok();
    if !ok {
        // SAFETY: valid out pointer.
        let _ = unsafe { GetWindowRect(h, &mut r) };
    }
    rect_of(r)
}

fn outer_rect(h: HWND) -> PxRect {
    let mut r = RECT::default();
    // SAFETY: valid out pointer.
    let _ = unsafe { GetWindowRect(h, &mut r) };
    rect_of(r)
}

fn client_origin(h: HWND) -> (PxRect, i32, i32) {
    let mut c = RECT::default();
    let mut p = POINT::default();
    // SAFETY: valid out pointers.
    unsafe {
        let _ = GetClientRect(h, &mut c);
        let _ = ClientToScreen(h, &mut p);
    }
    (rect_of(c), p.x, p.y)
}

fn near(a: PxRect, b: PxRect, tol: i32) -> bool {
    (a.left - b.left).abs() <= tol
        && (a.top - b.top).abs() <= tol
        && (a.right - b.right).abs() <= tol
        && (a.bottom - b.bottom).abs() <= tol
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

fn rect_str(r: PxRect) -> String {
    format!("{},{} {}x{}", r.left, r.top, r.width(), r.height())
}

// ---- test windows --------------------------------------------------------

unsafe extern "system" fn window_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_LBUTTONDOWN {
        CLICKS.fetch_add(1, Ordering::SeqCst);
    }
    DefWindowProcW(h, m, w, l)
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// Titled, resizable window.
    Normal,
    /// Caption plus thick frame with extra edge styles.
    Thick,
}

/// A window of this harness on its own message-loop thread.
struct Win {
    hwnd: isize,
    tid: u32,
    join: Option<JoinHandle<()>>,
}

impl Win {
    fn open(kind: Kind, area: PxRect) -> Win {
        let (tx, rx) = channel();
        let join = thread::spawn(move || {
            // SAFETY: creates, shows and pumps a window owned by this thread.
            unsafe {
                let hi = GetModuleHandleW(None).expect("module handle");
                let class = w!("DisplayWiseE2eWindow");
                let wc = WNDCLASSEXW {
                    cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                    lpfnWndProc: Some(window_proc),
                    hInstance: hi.into(),
                    lpszClassName: class,
                    ..Default::default()
                };
                RegisterClassExW(&wc);
                let (ex, style, title) = match kind {
                    Kind::Normal => (
                        WS_EX_TOPMOST,
                        WS_OVERLAPPEDWINDOW,
                        w!("DisplayWise e2e window"),
                    ),
                    Kind::Thick => (
                        WS_EX_TOPMOST | WS_EX_WINDOWEDGE | WS_EX_CLIENTEDGE | WS_EX_DLGMODALFRAME,
                        WS_CAPTION | WS_SYSMENU | WS_THICKFRAME,
                        w!("DisplayWise e2e thick window"),
                    ),
                };
                let h = CreateWindowExW(
                    ex,
                    class,
                    title,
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
                .expect("create window");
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
        let (hwnd, tid) = rx.recv().expect("window thread");
        Win {
            hwnd,
            tid,
            join: Some(join),
        }
    }

    fn h(&self) -> HWND {
        HWND(self.hwnd as *mut c_void)
    }

    fn visible(&self) -> PxRect {
        visible_frame(self.h())
    }

    fn zoomed(&self) -> bool {
        // SAFETY: a read.
        unsafe { IsZoomed(self.h()) }.as_bool()
    }

    fn maximize(&self) {
        // SAFETY: our own window.
        unsafe {
            let _ = ShowWindow(self.h(), SW_MAXIMIZE);
        }
    }

    /// Hit-test result for a screen point, as the window itself answers it.
    fn hit(&self, x: i32, y: i32) -> u32 {
        let lp = ((y as u16 as isize) << 16) | (x as u16 as isize);
        // SAFETY: WM_NCHITTEST carries no pointers; our own window.
        unsafe { SendMessageW(self.h(), WM_NCHITTEST, None, Some(LPARAM(lp))).0 as u32 }
    }

    /// First point of `points` the window answers with `want`.
    fn find_hit(&self, points: impl Iterator<Item = (i32, i32)>, want: u32) -> Option<(i32, i32)> {
        points.into_iter().find(|&(x, y)| self.hit(x, y) == want)
    }

    fn grab_caption(&self) -> Option<(i32, i32)> {
        let outer = outer_rect(self.h());
        let vis = self.visible();
        let (_, _, ctop) = client_origin(self.h());
        let top = outer.top.max(vis.top).max(0) + 1;
        let mut ys: Vec<i32> = (top..ctop - 1).collect();
        let mid = (top + ctop) / 2;
        ys.sort_by_key(|y| (y - mid).abs());
        // About 45 percent across the title bar: clear of the caption buttons
        // and of helper windows that other software pins to the left part of
        // a dragged window's title bar. Other positions when something covers it.
        let first = vis.left + vis.width() * 45 / 100;
        let mut xs: Vec<i32> = (vis.left + 40..vis.right - 200).step_by(20).collect();
        xs.sort_by_key(|x| (x - first).abs());
        let points = xs
            .into_iter()
            .flat_map(|x| ys.iter().map(move |y| (x, *y)))
            .filter(|(x, y)| owned(window_at(*x, *y)));
        self.find_hit(points, HTCAPTION)
    }

    fn grab_edge(&self, edge: u32) -> Option<(i32, i32)> {
        let o = outer_rect(self.h());
        let (cx, cy) = ((o.left + o.right) / 2, (o.top + o.bottom) / 2);
        let ks = (2..14).rev();
        match edge {
            e if e == HTRIGHT => self.find_hit(ks.map(|k| (o.right - k, cy)), e),
            e if e == HTLEFT => self.find_hit(ks.map(|k| (o.left + k, cy)), e),
            e if e == HTTOP => self.find_hit(ks.map(|k| (cx, o.top + k)), e),
            e if e == HTBOTTOM => self.find_hit(ks.map(|k| (cx, o.bottom - k)), e),
            e => self.find_hit(ks.map(|k| (o.right - k, o.bottom - k)), e),
        }
    }
}

impl Drop for Win {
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

// ---- panel windows -------------------------------------------------------

struct Found {
    visible_only: bool,
    list: Vec<(HWND, PxRect)>,
}

unsafe extern "system" fn collect(h: HWND, data: LPARAM) -> BOOL {
    // SAFETY: `data` is the address of the `Found` of the caller.
    let found = &mut *(data.0 as *mut Found);
    if owned(h)
        && class_of(h) == OVERLAY_CLASS
        && (!found.visible_only || IsWindowVisible(h).as_bool())
    {
        found.list.push((h, outer_rect(h)));
    }
    BOOL(1)
}

/// Switcher windows of this process (`visible_only` skips hidden ones).
fn overlays(visible_only: bool) -> Vec<(HWND, PxRect)> {
    let mut found = Found {
        visible_only,
        list: Vec::new(),
    };
    // SAFETY: the callback runs during this call only.
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&mut found as *mut Found as isize));
    }
    found.list
}

fn title_of(h: HWND) -> String {
    let mut text = [0u16; 128];
    // SAFETY: buffer and its length match.
    let n = unsafe { GetWindowTextW(h, &mut text) }.max(0) as usize;
    String::from_utf16_lossy(&text[..n])
}

/// Visible switcher windows with a given title.
fn titled(title: &str) -> Vec<(HWND, PxRect)> {
    overlays(true)
        .into_iter()
        .filter(|(h, _)| title_of(*h) == title)
        .collect()
}

fn panel_windows() -> Vec<(HWND, PxRect)> {
    titled("DisplayWise panel")
}

fn badge_windows() -> Vec<(HWND, PxRect)> {
    titled("DisplayWise badge")
}

/// Colour on the screen at a point (the composed desktop, layered windows included).
fn screen_rgb(x: i32, y: i32) -> (i32, i32, i32) {
    // SAFETY: reads one pixel of the screen.
    unsafe {
        let dc = GetDC(None);
        let c = GetPixel(dc, x, y).0;
        ReleaseDC(None, dc);
        (
            (c & 255) as i32,
            ((c >> 8) & 255) as i32,
            ((c >> 16) & 255) as i32,
        )
    }
}

fn close_to(p: (i32, i32, i32), c: displaywise_platform::raster::Color, tol: i32) -> bool {
    (p.0 - c.r as i32).abs() <= tol
        && (p.1 - c.g as i32).abs() <= tol
        && (p.2 - c.b as i32).abs() <= tol
}
struct Hazards(Vec<PxRect>, bool);

unsafe extern "system" fn collect_hazards(h: HWND, data: LPARAM) -> BOOL {
    // SAFETY: `data` is the address of the `Hazards` of the caller.
    let found = &mut *(data.0 as *mut Hazards);
    if !owned(h) && (found.1 || IsWindowVisible(h).as_bool()) {
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        let r = outer_rect(h);
        // Click-through windows never receive input, so only hit-testable ones count.
        let click_through = ex & WS_EX_TRANSPARENT.0 != 0;
        if ex & WS_EX_TOPMOST.0 != 0 && !click_through && r.width() > 2 && r.height() > 2 {
            if std::env::var_os("DW_E2E_VERBOSE").is_some() {
                eprintln!(
                    "E2E hazard {} class {} ex {ex:#x} visible {}",
                    rect_str(r),
                    class_of(h),
                    IsWindowVisible(h).as_bool()
                );
            }
            found.0.push(r);
        }
    }
    BOOL(1)
}

/// Always-on-top windows of other processes (read only); hidden ones too when
/// `include_hidden`, since they may show up at any time.
fn foreign_topmost_all(include_hidden: bool) -> Vec<PxRect> {
    let mut found = Hazards(Vec::new(), include_hidden);
    // SAFETY: the callback runs during this call only.
    unsafe {
        let _ = EnumWindows(
            Some(collect_hazards),
            LPARAM(&mut found as *mut Hazards as isize),
        );
    }
    found.0
}

/// Margin kept around foreign always-on-top windows.
const HAZARD_MARGIN: i32 = 14;

fn foreign_topmost() -> Vec<PxRect> {
    foreign_topmost_all(false)
}

fn center(r: PxRect) -> (i32, i32) {
    ((r.left + r.right) / 2, (r.top + r.bottom) / 2)
}

// ---- rig -----------------------------------------------------------------

struct Rig {
    displays: Vec<DisplayInfo>,
    _switcher: SwitcherHandle,
    last: Cell<Option<(i32, i32)>>,
    need_fg: Cell<bool>,
    /// Own window (handle, thread) whose title bar or edge the held button grabbed.
    grabbed: Cell<Option<(isize, u32)>>,
    /// Times a foreign window was under the cursor during an own move loop.
    tolerated: Cell<u32>,
    rows: std::cell::RefCell<Vec<(String, bool, String)>>,
    /// Foreign always-on-top windows that could sit above our own windows.
    hazards: std::cell::RefCell<Vec<PxRect>>,
}

impl Rig {
    fn new() -> Rig {
        let platform = displaywise_platform::current();
        let _ = platform.init_process();
        let displays = platform.displays().expect("display list");
        let switcher = SwitcherHandle::spawn(SwitcherSettings {
            enabled: true,
            mode: Default::default(),
        });
        thread::sleep(Duration::from_millis(400));
        Rig {
            displays,
            _switcher: switcher,
            last: Cell::new(None),
            need_fg: Cell::new(false),
            grabbed: Cell::new(None),
            tolerated: Cell::new(0),
            rows: Default::default(),
            hazards: Default::default(),
        }
    }

    fn abort(&self, why: &str) -> ! {
        eprintln!("E2E ABORT {why}");
        release_if_down();
        std::process::exit(4);
    }

    /// True while the grabbed own window is in the system move/size loop, so
    /// mouse input goes to that loop and not to the window under the cursor.
    fn in_move_loop(&self) -> bool {
        let Some((hwnd, tid)) = self.grabbed.get() else {
            return false;
        };
        let mut info = GUITHREADINFO {
            cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        // SAFETY: sized out structure; a read.
        let ok = unsafe { GetGUIThreadInfo(tid, &mut info) }.is_ok();
        ok && info.flags.0 & GUI_INMOVESIZE.0 != 0 && info.hwndMoveSize.0 as isize == hwnd
    }

    /// Safety gate before an input at (x, y).
    ///
    /// A foreign window under the point is tolerated only while an own window
    /// is in its move loop (the button is held on its title bar or edge and
    /// the loop captures the mouse); some software shows an always-on-top
    /// helper window under the cursor during every drag. It gets no click.
    fn guard(&self, x: i32, y: i32) {
        let under = window_at(x, y);
        if !owned(under) {
            if self.in_move_loop() {
                self.tolerated.set(self.tolerated.get() + 1);
                if std::env::var_os("DW_E2E_VERBOSE").is_some() {
                    eprintln!(
                        "E2E tolerated: foreign window {} under {x},{y} during own move loop",
                        rect_str(outer_rect(under))
                    );
                }
            } else {
                self.abort(&format!(
                    "a foreign window (class {}) is under {x},{y}",
                    class_of(under)
                ));
            }
        }
        if self.need_fg.get() {
            // SAFETY: a read.
            let fg = unsafe { GetForegroundWindow() };
            if !owned(fg) {
                self.abort(&format!(
                    "a foreign window has the foreground (class {})",
                    class_of(fg)
                ));
            }
        }
        if let Some((lx, ly)) = self.last.get() {
            let (cx, cy) = cursor();
            if (cx - lx).abs() > 2 || (cy - ly).abs() > 2 {
                self.abort(&format!("cursor left the expected area ({cx},{cy})"));
            }
        }
    }

    /// Moves the cursor with simulated input (exact pixel).
    fn mv(&self, x: i32, y: i32) {
        self.guard(x, y);
        // SAFETY: plain metric reads.
        let (vx, vy, vw, vh) = unsafe {
            (
                GetSystemMetrics(SM_XVIRTUALSCREEN),
                GetSystemMetrics(SM_YVIRTUALSCREEN),
                GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1),
                GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1),
            )
        };
        let ax = ((x - vx) * 65536 + vw - 1) / vw;
        let ay = ((y - vy) * 65536 + vh - 1) / vh;
        send_mouse(
            MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
            ax,
            ay,
        );
        if cursor() != (x, y) {
            // SAFETY: moves the cursor only.
            let _ = unsafe { SetCursorPos(x, y) };
        }
        self.last.set(Some((x, y)));
    }

    /// Puts the cursor on a spot without a path (first placement).
    fn teleport(&self, x: i32, y: i32) {
        if !owned(window_at(x, y)) {
            self.abort(&format!(
                "a foreign window (class {}) is under {x},{y}",
                class_of(window_at(x, y))
            ));
        }
        // SAFETY: moves the cursor only.
        let _ = unsafe { SetCursorPos(x, y) };
        self.last.set(Some((x, y)));
    }

    fn press(&self) {
        let (x, y) = cursor();
        // Never pressed over a foreign window, drag or not.
        if !owned(window_at(x, y)) {
            self.abort(&format!("a foreign window is under {x},{y} at press time"));
        }
        self.guard(x, y);
        BUTTON_DOWN.store(true, Ordering::SeqCst);
        send_mouse(MOUSEEVENTF_LEFTDOWN, 0, 0);
    }

    /// Presses on a title bar or edge of `win` and starts treating it as grabbed.
    fn press_grab(&self, win: &Win) {
        self.press();
        self.grabbed.set(Some((win.hwnd, win.tid)));
    }

    fn release(&self) {
        let (x, y) = cursor();
        if !owned(window_at(x, y)) && !self.in_move_loop() {
            self.abort(&format!(
                "button-up over a foreign window at {x},{y} would not be captured by an own move loop"
            ));
        }
        self.guard(x, y);
        BUTTON_DOWN.store(false, Ordering::SeqCst);
        send_mouse(MOUSEEVENTF_LEFTUP, 0, 0);
        self.grabbed.set(None);
    }

    /// Clicks once at a spot of an own window and checks the foreground.
    fn click(&self, x: i32, y: i32) {
        self.teleport(x, y);
        thread::sleep(Duration::from_millis(40));
        self.press();
        thread::sleep(Duration::from_millis(40));
        self.release();
        thread::sleep(Duration::from_millis(120));
    }

    /// First click on a new window: brings it to the front.
    fn activate(&self, win: &Win) {
        self.need_fg.set(false);
        let (c, ox, oy) = client_origin(win.h());
        let (x, y) = self.free_point(
            PxRect::from_size(ox, oy, c.width() as u32, c.height() as u32),
            true,
        );

        self.click(x, y);
        // SAFETY: a read.
        if !owned(unsafe { GetForegroundWindow() }) {
            self.abort("the test window did not become the foreground window");
        }
        self.need_fg.set(true);
    }

    /// Straight path in steps of at most `max_step` pixels, with a pause per
    /// step so the controller sees a move.
    ///
    /// When a foreign always-on-top window shows up on the way, no input is
    /// sent towards it: the path is planned again around it.
    fn path(&self, to: (i32, i32), max_step: i32, each: impl FnMut()) {
        self.path_into(PxRect::from_size(to.0, to.1, 1, 1), max_step, each);
    }

    /// Like [Rig::path], to a point of `area` chosen free of foreign
    /// always-on-top windows each time the path is planned. Returns the point.
    fn path_into(&self, area: PxRect, max_step: i32, mut each: impl FnMut()) -> (i32, i32) {
        if self.in_move_loop() {
            let to = if area.width() <= 1 && area.height() <= 1 {
                (area.left, area.top)
            } else {
                self.free_point(area, false)
            };
            let from = cursor();
            for p in self.route(from, to).unwrap_or_else(|| vec![to]) {
                self.leg(p, max_step, &mut each);
            }
            return to;
        }
        'plan: for attempt in 0..12 {
            self.refresh_hazards();
            // Inside the rectangle of a foreign window (over a part of it that
            // takes no hits): leave it by the nearest free side first.
            let here = cursor();
            let inside = self
                .hazards
                .borrow()
                .iter()
                .copied()
                .find(|r| r.contains(here.0, here.1));
            if let Some(r) = inside {
                let m = HAZARD_MARGIN + 2;
                let mut exits = [
                    (r.left - m, here.1),
                    (r.right + m, here.1),
                    (here.0, r.top - m),
                    (here.0, r.bottom + m),
                ];
                exits.sort_by_key(|p| (p.0 - here.0).abs() + (p.1 - here.1).abs());
                let exit = exits[attempt % 4];
                if !self.leg(exit, 6, &mut each) {
                    thread::sleep(Duration::from_millis(60));
                }
                continue 'plan;
            }
            let to = if area.width() <= 1 && area.height() <= 1 {
                (area.left, area.top)
            } else {
                self.free_point(area, false)
            };
            let from = cursor();
            let Some(route) = self.route(from, to) else {
                self.abort(&format!(
                    "no path free of foreign always-on-top windows from {from:?} to {to:?}, hazards {:?}",
                    self.hazards.borrow()
                ));
            };
            for p in route {
                if !self.leg(p, max_step, &mut each) {
                    thread::sleep(Duration::from_millis(60));
                    continue 'plan;
                }
            }
            return to;
        }
        self.abort("foreign windows kept blocking the path");
    }

    /// Corner points of a path from `a` to `b` that keeps clear of hazards.
    fn route(&self, a: (i32, i32), b: (i32, i32)) -> Option<Vec<(i32, i32)>> {
        if self.segment_free(a, b) {
            return Some(vec![b]);
        }
        let (lo_x, hi_x, lo_y, hi_y) = self.displays.iter().fold(
            (i32::MAX, i32::MIN, i32::MAX, i32::MIN),
            |(lx, hx, ly, hy), d| {
                (
                    lx.min(d.x),
                    hx.max(d.x + d.width as i32),
                    ly.min(d.y),
                    hy.max(d.y + d.height as i32),
                )
            },
        );
        let mut best: Option<(i32, Vec<(i32, i32)>)> = None;
        let mut x = lo_x;
        while x < hi_x {
            let (p, q) = ((x, a.1), (x, b.1));
            if self.segment_free(a, p) && self.segment_free(p, q) && self.segment_free(q, b) {
                let cost = (x - a.0).abs() + (x - b.0).abs();
                if best.as_ref().is_none_or(|(c, _)| cost < *c) {
                    best = Some((cost, vec![p, q, b]));
                }
            }
            x += 40;
        }
        let mut y = lo_y;
        while y < hi_y {
            let (p, q) = ((a.0, y), (b.0, y));
            if self.segment_free(a, p) && self.segment_free(p, q) && self.segment_free(q, b) {
                let cost = (y - a.1).abs() + (y - b.1).abs();
                if best.as_ref().is_none_or(|(c, _)| cost < *c) {
                    best = Some((cost, vec![p, q, b]));
                }
            }
            y += 40;
        }
        best.map(|(_, r)| r)
    }
    /// One straight leg. Returns false, before sending anything, when the next
    /// step would land on a foreign window.
    fn leg(&self, to: (i32, i32), max_step: i32, each: &mut impl FnMut()) -> bool {
        let (fx, fy) = cursor();
        let dist = (to.0 - fx).abs().max((to.1 - fy).abs());
        let steps = (dist / max_step.max(1)).max(1);
        for i in 1..=steps {
            let x = fx + (to.0 - fx) * i / steps;
            let y = fy + (to.1 - fy) * i / steps;
            if !owned(window_at(x, y)) && !self.in_move_loop() {
                if std::env::var_os("DW_E2E_VERBOSE").is_some() {
                    eprintln!(
                        "E2E replan: {} {} under {x},{y}, cursor {:?}, t {}",
                        class_of(window_at(x, y)),
                        rect_str(outer_rect(window_at(x, y))),
                        cursor(),
                        now_ms()
                    );
                }
                return false;
            }
            self.mv(x, y);
            thread::sleep(Duration::from_millis(18));
            each();
        }
        true
    }

    /// Adds the foreign always-on-top windows seen now to those seen before:
    /// some show up only while a window is dragged and stay in place.
    fn refresh_hazards(&self) {
        if self.in_move_loop() {
            return;
        }
        let mut known = self.hazards.borrow_mut();
        for r in foreign_topmost() {
            if !known.contains(&r) {
                known.push(r);
            }
        }
    }

    fn hazard_at(&self, x: i32, y: i32, margin: i32) -> bool {
        self.hazards.borrow().iter().any(|r| {
            x >= r.left - margin
                && x < r.right + margin
                && y >= r.top - margin
                && y < r.bottom + margin
        })
    }

    fn rect_hits_hazard(&self, r: PxRect, margin: i32) -> bool {
        self.hazards.borrow().iter().any(|h| {
            r.left < h.right + margin
                && r.right > h.left - margin
                && r.top < h.bottom + margin
                && r.bottom > h.top - margin
        })
    }

    /// Point of `area` nearest its centre that no foreign always-on-top
    /// window covers.
    fn free_point(&self, area: PxRect, inside_own_window: bool) -> (i32, i32) {
        let (cx, cy) = center(area);
        let mut best: Option<(i32, (i32, i32))> = None;
        let mut y = area.top + 24;
        while y < area.bottom - 24 {
            let mut x = area.left + 24;
            while x < area.right - 24 {
                if !self.hazard_at(x, y, HAZARD_MARGIN)
                    && (!inside_own_window || owned(window_at(x, y)))
                {
                    let d = (x - cx).abs() + (y - cy).abs();
                    if best.is_none_or(|(b, _)| d < b) {
                        best = Some((d, (x, y)));
                    }
                }
                x += 12;
            }
            y += 12;
        }
        match best {
            Some((_, p)) => p,
            None => self.abort("no point free of foreign always-on-top windows"),
        }
    }

    fn segment_free(&self, a: (i32, i32), b: (i32, i32)) -> bool {
        let n = ((b.0 - a.0).abs().max((b.1 - a.1).abs()) / 8).max(1);
        (1..=n).all(|i| {
            let (x, y) = (a.0 + (b.0 - a.0) * i / n, a.1 + (b.1 - a.1) * i / n);
            // Near the start the cursor may already sit inside the margin.
            let near_start = (x - a.0).abs().max((y - a.1).abs()) < 3 * HAZARD_MARGIN;
            let margin = if near_start { 1 } else { HAZARD_MARGIN };
            !self.hazards.borrow().iter().any(|r| {
                x >= r.left - margin
                    && x < r.right + margin
                    && y >= r.top - margin
                    && y < r.bottom + margin
            })
        })
    }

    fn display_of(&self, d: usize) -> &DisplayInfo {
        &self.displays[d]
    }

    fn monitor(&self, d: usize) -> PxRect {
        let i = self.display_of(d);
        PxRect::from_size(i.x, i.y, i.width, i.height)
    }

    fn start_rect(&self, d: usize) -> PxRect {
        let wk = self.display_of(d).work;
        let w = 520.min(wk.width() - 200).max(240);
        let h = 340.min(wk.height() - 240).max(200);
        let mut y = wk.top + 100;
        while y + h < wk.bottom - 60 {
            let mut x = wk.left + 100;
            while x + w < wk.right - 60 {
                let r = PxRect::from_size(x, y, w as u32, h as u32);
                if !self.rect_hits_hazard(r, 90) {
                    return r;
                }
                x += 60;
            }
            y += 60;
        }
        self.abort("no start position free of foreign always-on-top windows")
    }

    fn record(&self, name: &str, ok: bool, detail: String) {
        println!(
            "E2E | {} | {name} | {detail}",
            if ok { "PASS" } else { "FAIL" }
        );
        self.rows.borrow_mut().push((name.to_owned(), ok, detail));
    }

    fn finish(&self) {
        disarm();
        let rows = self.rows.borrow();
        let failed: Vec<_> = rows.iter().filter(|r| !r.1).map(|r| r.0.clone()).collect();
        println!(
            "E2E summary: {} cases, {} failed, foreign helper window under the cursor during own move loops {} times",
            rows.len(),
            failed.len(),
            self.tolerated.get()
        );
        assert!(failed.is_empty(), "failed cases: {failed:?}");
    }

    // ---- cases -----------------------------------------------------------

    fn theme(&self) -> Theme {
        Theme::for_mode(apps_use_light_theme())
    }

    fn work_of(&self, d: usize) -> PxRect {
        self.display_of(d).work
    }

    /// Expected rectangle of a region inside a work area, from plain arithmetic.
    fn expected(work: PxRect, r: &Reg) -> PxRect {
        let (w, h) = (work.width(), work.height());
        PxRect {
            left: work.left + w * r.cols.0 / 2,
            right: work.left + w * r.cols.1 / 2,
            top: work.top + h * r.rows.0 / 2,
            bottom: work.top + h * r.rows.1 / 2,
        }
    }

    fn px(dpi: u32, v: f32) -> i32 {
        displaywise_platform::geometry::logical_to_physical(v, dpi)
    }

    /// The two cards of the panel, from the panel window rectangle the system
    /// reports and the logical sizes of the layout: (bounds, display card, layout card).
    fn cards(&self, surface: PxRect, dpi: u32) -> (PxRect, PxRect, PxRect) {
        let px = |v: f32| Self::px(dpi, v);
        let m = shadow_margin(dpi);
        let bounds = PxRect {
            left: surface.left + m,
            top: surface.top + m,
            right: surface.right - m,
            bottom: surface.bottom - m,
        };
        let n = self.displays.len() as i32;
        let cx = (bounds.left + bounds.right) / 2;
        let dw = n * px(model::BUTTON_W) + (n - 1) * px(model::GAP) + 2 * px(model::DISPLAY_PAD);
        let dh = px(model::BUTTON_H) + 2 * px(model::DISPLAY_PAD);
        let lw = 3 * px(model::BOX_W) + 2 * px(model::GAP) + 2 * px(model::LAYOUT_PAD_X);
        let lh = px(model::BOX_H) + 2 * px(model::LAYOUT_PAD_Y);
        let display = PxRect::from_size(cx - dw / 2, bounds.top, dw as u32, dh as u32);
        let layout = PxRect::from_size(cx - lw / 2, bounds.bottom - lh, lw as u32, lh as u32);
        (bounds, display, layout)
    }

    /// Screen point of the middle of a region cell.
    fn cell_point(&self, surface: PxRect, dpi: u32, r: &Reg) -> (i32, i32) {
        let px = |v: f32| Self::px(dpi, v);
        let (_, _, layout) = self.cards(surface, dpi);
        let box_left =
            layout.left + px(model::LAYOUT_PAD_X) + r.boxed * (px(model::BOX_W) + px(model::GAP));
        let box_top = layout.top + px(model::LAYOUT_PAD_Y);
        (
            box_left + px(model::BOX_W) * r.at.0 / 4,
            box_top + px(model::BOX_H) * r.at.1 / 4,
        )
    }

    /// Screen point of the middle of a display button.
    fn button_point(&self, surface: PxRect, dpi: u32, i: usize) -> (i32, i32) {
        let px = |v: f32| Self::px(dpi, v);
        let (_, display, _) = self.cards(surface, dpi);
        (
            display.left
                + px(model::DISPLAY_PAD)
                + i as i32 * (px(model::BUTTON_W) + px(model::GAP))
                + px(model::BUTTON_W) / 2,
            display.top + px(model::DISPLAY_PAD) + px(model::BUTTON_H) / 2,
        )
    }

    /// Expected preview rectangle: the target inset by 12 points.
    fn inset(r: PxRect, dpi: u32) -> PxRect {
        let d = Self::px(dpi, model::PREVIEW_INSET);
        PxRect {
            left: r.left + d,
            top: r.top + d,
            right: r.right - d,
            bottom: r.bottom - d,
        }
    }

    /// Starts a drag of a new window: press on the title bar and move one pixel
    /// every 45 ms until the panel is up; records how far the window had moved
    /// and where the cursor was when it appeared.
    fn begin_at(&self, label: &str, kind: Kind, area: PxRect, maximized: bool) -> Option<Drag> {
        arm();
        self.refresh_hazards();
        let win = Win::open(kind, area);
        thread::sleep(Duration::from_millis(250));
        self.activate(&win);
        if maximized {
            win.maximize();
            thread::sleep(Duration::from_millis(400));
        }
        let Some(grab) = win.grab_caption() else {
            self.record(label, false, "no title bar point found".into());
            self.need_fg.set(false);
            return None;
        };
        let start_frame = win.visible();
        let was_zoomed = win.zoomed();
        self.teleport(grab.0, grab.1);
        thread::sleep(Duration::from_millis(60));
        self.press_grab(&win);
        thread::sleep(Duration::from_millis(60));
        let mut up = false;
        let mut moved = None;
        let mut at = cursor();
        // A maximized window is restored by the first move and then needs 4 px more.
        for _ in 0..40 {
            let c = cursor();
            self.path((c.0 + 1, c.1), 1, || {});
            if wait_until(45, || panel_windows().len() == 1) {
                up = true;
                at = cursor();
                let f = win.visible();
                if !was_zoomed {
                    let (dx, dy) = (f.left - start_frame.left, f.top - start_frame.top);
                    moved = Some(((dx * dx + dy * dy) as f64).sqrt());
                }
                break;
            }
        }
        thread::sleep(Duration::from_millis(150));
        Some(Drag {
            win,
            start_frame,
            was_zoomed,
            up,
            at,
            moved,
        })
    }

    fn begin(&self, label: &str, kind: Kind, d: usize, maximized: bool) -> Option<Drag> {
        let area = self.start_rect(d);
        self.begin_at(label, kind, area, maximized)
    }

    /// Placement of the panel relative to the cursor where it appeared:
    /// (below by 48 points or flipped above by 24, centred or clamped, 16 points from every edge).
    fn placement(&self, drag: &Drag, d: usize) -> (bool, String) {
        let dpi = self.display_of(d).dpi;
        let work = self.work_of(d);
        let Some((_, surface)) = panel_windows().first().copied() else {
            return (false, "no panel".into());
        };
        let (b, _, _) = self.cards(surface, dpi);
        let m = Self::px(dpi, model::EDGE_MARGIN);
        let below = b.top - drag.at.1;
        let above = drag.at.1 - b.bottom;
        let want_below = Self::px(dpi, model::BELOW_CURSOR);
        let want_above = Self::px(dpi, model::ABOVE_CURSOR);
        let clamped_v = b.top == work.top + m || b.bottom == work.bottom - m;
        let vertical =
            (below - want_below).abs() <= 2 || (above - want_above).abs() <= 2 || clamped_v;
        let dx = (b.left + b.right) / 2 - drag.at.0;
        let clamped_h = b.left == work.left + m || b.right == work.right - m;
        let horizontal = dx.abs() <= 2 || clamped_h;
        let margins = b.left - work.left >= m
            && b.top - work.top >= m
            && work.right - b.right >= m
            && work.bottom - b.bottom >= m;
        let threshold = drag.moved.is_none_or(|v| (4.0..=6.5).contains(&v));
        // Tight sizes of DW-D19: the layout card is 3 boxes + 2 gaps + 2 insets wide,
        // both cards are one box high plus 2 insets, with a 4 point gap between them.
        let px = |v: f32| Self::px(dpi, v);
        let want_w = (3 * px(model::BOX_W) + 2 * px(model::GAP) + 2 * px(model::LAYOUT_PAD_X)).max(
            self.displays.len() as i32 * px(model::BUTTON_W)
                + (self.displays.len() as i32 - 1) * px(model::GAP)
                + 2 * px(model::DISPLAY_PAD),
        );
        let want_h = px(model::BUTTON_H)
            + 2 * px(model::DISPLAY_PAD)
            + px(model::CARD_GAP)
            + px(model::BOX_H)
            + 2 * px(model::LAYOUT_PAD_Y);
        let size_ok = (b.width() - want_w).abs() <= 1 && (b.height() - want_h).abs() <= 1;
        (
            vertical && horizontal && margins && threshold && size_ok,
            format!(
                "cursor at appearance {},{} | panel {} | top minus cursor {below} (want {want_below}) or cursor minus bottom {above} (want {want_above}) | centre minus cursor x {dx} | size {}x{} (want {want_w}x{want_h}) | 16-point margins {margins} | window moved {} px before it appeared",
                drag.at.0,
                drag.at.1,
                rect_str(b),
                b.width(),
                b.height(),
                drag.moved.map_or("n/a (maximized)".to_owned(), |v| format!("{v:.1}"))
            ),
        )
    }

    fn preview_windows() -> Vec<(HWND, PxRect)> {
        titled("DisplayWise preview")
    }

    /// Before a drop: moves the cursor, inside the cell around `point`, to the
    /// nearest spot with no foreign window under it, so no other software's
    /// drop target sits under the release. Returns false when there is none.
    fn settle_in_cell(&self, point: (i32, i32), half: (i32, i32)) -> bool {
        if owned(window_at(point.0, point.1)) {
            return true;
        }
        let mut best: Option<(i32, (i32, i32))> = None;
        let mut y = point.1 - half.1 + 3;
        while y < point.1 + half.1 - 2 {
            let mut x = point.0 - half.0 + 3;
            while x < point.0 + half.0 - 2 {
                if owned(window_at(x, y)) {
                    let d = (x - point.0).abs() + (y - point.1).abs();
                    if best.is_none_or(|(b, _)| d < b) {
                        best = Some((d, (x, y)));
                    }
                }
                x += 3;
            }
            y += 3;
        }
        match best {
            Some((_, p)) => {
                self.leg(p, 3, &mut || {});
                thread::sleep(Duration::from_millis(150));
                owned(window_at(p.0, p.1))
            }
            None => false,
        }
    }

    /// Drag a window onto one region of the layout row and drop it there.
    fn region_case(&self, kind: Kind, d: usize, r: &Reg, maximized: bool) {
        let label = format!(
            "{}{}display {d} region {}",
            if kind == Kind::Thick {
                "thick-frame "
            } else {
                ""
            },
            if maximized { "maximized " } else { "" },
            r.name
        );
        let Some(drag) = self.begin(&label, kind, d, maximized) else {
            return;
        };
        let win = &drag.win;
        let work = self.work_of(d);
        let dpi = self.display_of(d).dpi;
        let target = Self::expected(work, r);
        let theme = self.theme();
        let (placed_ok, placement) = self.placement(&drag, d);
        let surface = panel_windows().first().map(|(_, r)| *r).unwrap_or(work);
        let badges = badge_windows().len();
        // No focus taken: the foreground window is still the dragged one.
        // SAFETY: a read.
        let fg_ok = unsafe { GetForegroundWindow() } == win.h();
        let point = self.cell_point(surface, dpi, r);
        self.path(point, 40, || {});
        let hot = wait_until(900, || {
            close_to(screen_rgb(point.0, point.1), theme.accent, 36)
        });
        let want_preview = Self::inset(target, dpi);
        let preview_ok = wait_until(900, || {
            Self::preview_windows()
                .iter()
                .any(|(_, p)| near(*p, want_preview, 1))
        });
        let previews = Self::preview_windows();
        let other = &REGS[(REGS.iter().position(|x| x.name == r.name).unwrap() + 3) % 8];
        let other_point = self.cell_point(surface, dpi, other);
        let other_idle = other.boxed == r.boxed
            || !close_to(screen_rgb(other_point.0, other_point.1), theme.accent, 36);
        thread::sleep(Duration::from_millis(100));
        // half the size of the cell: a quarter is half a box wide and high
        let bw = Self::px(dpi, model::BOX_W);
        let bh = Self::px(dpi, model::BOX_H);
        let half = match r.boxed {
            0 => (bw / 4, bh / 4),
            1 => (bw / 4, bh / 2),
            _ => (bw / 2, bh / 4),
        };
        let drop_clear = self.settle_in_cell(point, half);
        let drop_point = cursor();
        let before_release = win.visible();
        let under = window_at(drop_point.0, drop_point.1);
        let foreign_under = !owned(under);
        let foreign_class = if foreign_under {
            let mut wr = RECT::default();
            // SAFETY: valid out pointer.
            let _ = unsafe { GetWindowRect(under, &mut wr) };
            format!(
                "{} {},{} {}x{}",
                class_of(under),
                wr.left,
                wr.top,
                wr.right - wr.left,
                wr.bottom - wr.top
            )
        } else {
            String::new()
        };
        self.release();
        let placed_exact = wait_until(2500, || near(win.visible(), target, 1));
        // A device software helper window can cover the whole cell and act on
        // the same drop, so the final frame is then not the panel's doing. With
        // no clear spot and a foreign window under the release, the cell is
        // judged by the hot fill, the preview and the placement model (all
        // still required below) and the cause is printed. Other cases stay strict.
        let covered = foreign_under && !drop_clear;
        let placed = placed_exact || covered;
        let note = if covered && !placed_exact {
            format!(" (final frame not required: cell covered by the foreign window {foreign_class:?}, no clear spot)")
        } else {
            String::new()
        };
        let after = win.visible();
        let (idle_ok, idle_detail) = self.idle_clean();
        let clicks = self.click_through(win);
        let still_zoomed = win.zoomed();
        let ok = drag.up
            && badges == self.displays.len()
            && placed_ok
            && fg_ok
            && hot
            && other_idle
            && preview_ok
            && placed
            && idle_ok
            && clicks
            && !still_zoomed;
        self.record(
            &label,
            ok,
            format!(
                "start {}{} | panel up {} badges {badges} | {placement} | foreground kept {fg_ok} | cell hot {hot} other idle {other_idle} | preview {} expected {} ok {preview_ok} | before release {} expected {} got {} placed {placed_exact}{note} zoomed {still_zoomed} foreign window under the drop point {foreign_under} {foreign_class:?} at {drop_point:?} (moved to a clear spot {drop_clear}) | {idle_detail} | click reaches window {clicks}",
                rect_str(drag.start_frame),
                if drag.was_zoomed { " (maximized)" } else { "" },
                drag.up,
                previews.iter().map(|(_, p)| rect_str(*p)).collect::<Vec<_>>().join(", "),
                rect_str(want_preview),
                rect_str(before_release),
                rect_str(target),
                rect_str(after),
            ),
        );
        self.need_fg.set(false);
    }

    /// Hover the display button: the whole work area is previewed; the drop
    /// maximizes the window on that display.
    fn button_case(&self, d: usize) {
        let label = format!("display button drop maximizes display {d}");
        let Some(drag) = self.begin(&label, Kind::Normal, d, false) else {
            return;
        };
        let win = &drag.win;
        let work = self.work_of(d);
        let dpi = self.display_of(d).dpi;
        let surface = panel_windows().first().map(|(_, r)| *r).unwrap_or(work);
        let point = self.button_point(surface, dpi, d);
        self.path(point, 40, || {});
        let want_preview = Self::inset(work, dpi);
        let preview_ok = wait_until(900, || {
            Self::preview_windows()
                .iter()
                .any(|(_, p)| near(*p, want_preview, 1))
        });
        let previews = Self::preview_windows();
        self.release();
        let zoomed = wait_until(2500, || win.zoomed());
        thread::sleep(Duration::from_millis(300));
        let after = win.visible();
        let fills = near(after, work, 1);
        let (idle_ok, idle_detail) = self.idle_clean();
        let clicks = self.click_through(win);
        self.record(
            &label,
            drag.up && preview_ok && zoomed && fills && idle_ok && clicks,
            format!(
                "preview {} expected {} ok {preview_ok} | after drop {} zoomed {zoomed} equals the work area {} {fills} | {idle_detail} | click reaches window {clicks}",
                previews.iter().map(|(_, p)| rect_str(*p)).collect::<Vec<_>>().join(", "),
                rect_str(want_preview),
                rect_str(after),
                rect_str(work)
            ),
        );
        self.need_fg.set(false);
    }

    /// A window near the bottom: the panel flips above the cursor.
    fn bottom_case(&self, d: usize) {
        let label = format!("panel flips above the cursor near the bottom display {d}");
        let work = self.work_of(d);
        let area = PxRect::from_size(
            work.left + 300,
            work.bottom - 220,
            560.min(work.width() as u32 - 400),
            200,
        );
        let Some(drag) = self.begin_at(&label, Kind::Normal, area, false) else {
            return;
        };
        let dpi = self.display_of(d).dpi;
        let (placed_ok, placement) = self.placement(&drag, d);
        let surface = panel_windows().first().map(|(_, r)| *r).unwrap_or(work);
        let (b, _, _) = self.cards(surface, dpi);
        let flipped = b.bottom < drag.at.1;
        self.release();
        let (idle_ok, idle_detail) = self.idle_clean();
        self.record(
            &label,
            drag.up && placed_ok && flipped && idle_ok,
            format!("{placement} | above the cursor {flipped} | {idle_detail}"),
        );
        self.need_fg.set(false);
    }
    /// A drop away from the panel leaves the window where it was dropped.
    fn outside_case(&self, d: usize) {
        let label = format!("drop outside the panel display {d}");
        let Some(drag) = self.begin(&label, Kind::Normal, d, false) else {
            return;
        };
        let win = &drag.win;
        let c = cursor();
        let work = self.work_of(d);
        // Away from the panel (which stays in place) and from the work area edges.
        let to = (
            (c.0 - 260).max(work.left + 40),
            (c.1 - 120).max(work.top + 40),
        );
        self.path(to, 30, || {});
        thread::sleep(Duration::from_millis(150));
        let panel_here = panel_windows().first().is_some_and(|(_, r)| {
            let m = shadow_margin(self.display_of(d).dpi);
            r.left + m <= to.0 && to.0 < r.right - m && r.top + m <= to.1 && to.1 < r.bottom - m
        });
        let no_preview = Self::preview_windows().is_empty();
        let before = win.visible();
        self.release();
        thread::sleep(Duration::from_millis(700));
        let after = win.visible();
        let stayed = near(before, after, 1);
        let (idle_ok, idle_detail) = self.idle_clean();
        let clicks = self.click_through(win);
        self.record(
            &label,
            drag.up && !panel_here && no_preview && stayed && idle_ok && clicks,
            format!(
                "panel up {} | cursor on the panel {panel_here} | no preview {no_preview} | before release {} after {} stayed {stayed} | {idle_detail} | click reaches window {clicks}",
                drag.up,
                rect_str(before),
                rect_str(after)
            ),
        );
        self.need_fg.set(false);
    }

    /// Escape during the move puts the window back and places nothing, even over a region.
    fn escape_case(&self, d: usize) {
        let label = format!("escape cancels display {d}");
        let Some(drag) = self.begin(&label, Kind::Normal, d, false) else {
            return;
        };
        let win = &drag.win;
        let dpi = self.display_of(d).dpi;
        let panels = panel_windows();
        let surface = panels.first().map(|(_, r)| *r).unwrap_or_default_rect();
        let r = &REGS[4];
        let point = self.cell_point(surface, dpi, r);
        self.path(point, 40, || {});
        thread::sleep(Duration::from_millis(200));
        // Posted to the harness window: the move loop handles it.
        // SAFETY: posts a key message to our own window.
        unsafe {
            let _ = PostMessageW(
                Some(win.h()),
                WM_KEYDOWN,
                WPARAM(VK_ESCAPE.0 as usize),
                LPARAM(0),
            );
            let _ = PostMessageW(
                Some(win.h()),
                WM_KEYUP,
                WPARAM(VK_ESCAPE.0 as usize),
                LPARAM(0),
            );
        }
        let ended = wait_until(1500, || !self.in_move_loop());
        let mut note = String::new();
        if !ended {
            // The loop did not take the posted key: send one Escape, only while
            // the foreground window is the harness window.
            // SAFETY: a read.
            if owned(unsafe { GetForegroundWindow() }) {
                send_escape();
                note = " (key sent)".to_owned();
            }
        }
        let ended = ended || wait_until(1500, || !self.in_move_loop());
        self.release();
        thread::sleep(Duration::from_millis(600));
        let after = win.visible();
        let back = near(after, drag.start_frame, 1);
        let (idle_ok, idle_detail) = self.idle_clean();
        let clicks = self.click_through(win);
        self.record(
            &label,
            drag.up && ended && back && idle_ok && clicks,
            format!(
                "panel up {} | loop ended {ended}{note} | start {} final {} back {back} | {idle_detail} | click reaches window {clicks}",
                drag.up,
                rect_str(drag.start_frame),
                rect_str(after)
            ),
        );
        self.need_fg.set(false);
    }

    /// Verifies a click reaches the test window (nothing blocks it).
    fn click_through(&self, win: &Win) -> bool {
        let before = CLICKS.load(Ordering::SeqCst);
        let (c, ox, oy) = client_origin(win.h());
        let (x, y) = self.free_point(
            PxRect::from_size(ox, oy, c.width() as u32, c.height() as u32),
            true,
        );
        self.click(x, y);
        wait_until(500, || CLICKS.load(Ordering::SeqCst) > before)
    }

    /// Windows gone after a drag, and none left under the old panel cells.
    fn idle_clean(&self) -> (bool, String) {
        let gone = wait_until(1500, || overlays(false).is_empty());
        (
            gone,
            format!("switcher windows left {}", overlays(false).len()),
        )
    }

    /// Resize from one edge: no panel ever, nothing placed.
    fn resize_case(&self, d: usize, edge: u32, edge_name: &str, delta: (i32, i32)) {
        arm();
        self.refresh_hazards();
        let label = format!("resize {edge_name} display {d}");
        let win = Win::open(Kind::Normal, self.start_rect(d));
        thread::sleep(Duration::from_millis(250));
        self.activate(&win);
        let Some(grab) = win.grab_edge(edge) else {
            self.record(&label, false, "no edge point found".into());
            self.need_fg.set(false);
            return;
        };
        let start = win.visible();
        self.teleport(grab.0, grab.1);
        thread::sleep(Duration::from_millis(60));
        self.press_grab(&win);
        thread::sleep(Duration::from_millis(60));
        let mut seen = 0usize;
        self.path((grab.0 + delta.0, grab.1 + delta.1), 3, || {
            seen = seen.max(overlays(false).len());
        });
        thread::sleep(Duration::from_millis(250));
        seen = seen.max(overlays(false).len());
        let before_release = win.visible();
        self.release();
        thread::sleep(Duration::from_millis(600));
        let after = win.visible();
        seen = seen.max(overlays(false).len());
        let resized = (before_release.width() - start.width()).abs() > 20
            || (before_release.height() - start.height()).abs() > 20;
        let unplaced = near(before_release, after, 1);
        let work = self.work_of(d);
        let any_region = REGS.iter().any(|r| near(after, Self::expected(work, r), 1));
        let (idle_ok, idle_detail) = self.idle_clean();
        self.record(
            &label,
            seen == 0 && resized && unplaced && !any_region && idle_ok,
            format!(
                "switcher windows seen {seen} | start {} dragged {} final {} resized {resized} unplaced {unplaced} equals a region {any_region} | {idle_detail}",
                rect_str(start),
                rect_str(before_release),
                rect_str(after)
            ),
        );
        self.need_fg.set(false);
    }

    /// Press and release on the title bar without moving.
    fn click_case(&self, d: usize) {
        arm();
        self.refresh_hazards();
        let label = format!("click without movement display {d}");
        let win = Win::open(Kind::Normal, self.start_rect(d));
        thread::sleep(Duration::from_millis(250));
        self.activate(&win);
        let Some(grab) = win.grab_caption() else {
            self.record(&label, false, "no title bar point found".into());
            self.need_fg.set(false);
            return;
        };
        let start = win.visible();
        self.teleport(grab.0, grab.1);
        thread::sleep(Duration::from_millis(60));
        self.press();
        thread::sleep(Duration::from_millis(400));
        let seen_down = overlays(false).len();
        self.release();
        thread::sleep(Duration::from_millis(500));
        let seen_after = overlays(false).len();
        let after = win.visible();
        let unmoved = near(start, after, 1);
        self.record(
            &label,
            seen_down == 0 && seen_after == 0 && unmoved,
            format!(
                "switcher windows while held {seen_down}, after {seen_after} | start {} final {} unmoved {unmoved}",
                rect_str(start),
                rect_str(after)
            ),
        );
        self.need_fg.set(false);
    }

    /// With two or more displays: hover each display button, check the badge
    /// of that display lights and a region drop goes to that display.
    fn display_button_case(&self, from: usize, to: usize) {
        let label = format!("display button {from}->{to} then right half");
        let Some(drag) = self.begin(&label, Kind::Normal, from, false) else {
            return;
        };
        let win = &drag.win;
        let dpi = self.display_of(from).dpi;
        let theme = self.theme();
        let panels = panel_windows();
        let surface = panels.first().map(|(_, r)| *r).unwrap_or_default_rect();
        let (bx, by) = self.button_point(surface, dpi, to);
        self.path((bx, by), 40, || {});
        let badges = badge_windows();
        let lit = wait_until(900, || {
            badge_windows().iter().any(|(_, r)| {
                let want = self.monitor(to);
                r.left >= want.left
                    && r.right <= want.right
                    && r.top >= want.top
                    && r.bottom <= want.bottom
                    && close_to(
                        screen_rgb(r.left + 12 * dpi as i32 / 96, r.top + 12 * dpi as i32 / 96),
                        theme.accent,
                        40,
                    )
            })
        });
        let r = &REGS[5];
        let point = self.cell_point(surface, dpi, r);
        self.path(point, 40, || {});
        thread::sleep(Duration::from_millis(150));
        let target = Self::expected(self.work_of(to), r);
        self.release();
        let placed = wait_until(2500, || near(win.visible(), target, 2));
        let (idle_ok, idle_detail) = self.idle_clean();
        self.record(
            &label,
            drag.up && badges.len() == self.displays.len() && lit && placed && idle_ok,
            format!(
                "badges {} lit {lit} | expected {} got {} placed {placed} | {idle_detail}",
                badges.len(),
                rect_str(target),
                rect_str(win.visible())
            ),
        );
        self.need_fg.set(false);
    }
}

trait OrEmpty {
    fn unwrap_or_default_rect(self) -> PxRect;
}

impl OrEmpty for Option<PxRect> {
    fn unwrap_or_default_rect(self) -> PxRect {
        self.unwrap_or(PxRect::from_size(0, 0, 1, 1))
    }
}

/// One Escape key press and release, sent to the foreground window.
fn send_escape() {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP,
    };
    let key = |flags: KEYBD_EVENT_FLAGS| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VK_ESCAPE,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let inputs = [key(KEYBD_EVENT_FLAGS(0)), key(KEYEVENTF_KEYUP)];
    // SAFETY: two fully initialised input records and their size.
    unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
}

/// A drag in progress.
struct Drag {
    win: Win,
    start_frame: PxRect,
    was_zoomed: bool,
    up: bool,
    /// Cursor when the panel appeared.
    at: (i32, i32),
    /// Distance the window had moved when the panel appeared (not for a maximized start).
    moved: Option<f64>,
}

/// One of the eight regions: where its cell is inside the layout row and what
/// part of the work area it stands for, as plain numbers.
struct Reg {
    name: &'static str,
    /// Index of the layout box (0 quarters, 1 left and right, 2 top and bottom).
    boxed: i32,
    /// Middle of the cell inside its box, in quarters of width and height.
    at: (i32, i32),
    /// Columns (halves of the width) the region covers.
    cols: (i32, i32),
    /// Rows (halves of the height) the region covers.
    rows: (i32, i32),
}

const REGS: [Reg; 8] = [
    Reg {
        name: "top-left",
        boxed: 0,
        at: (1, 1),
        cols: (0, 1),
        rows: (0, 1),
    },
    Reg {
        name: "top-right",
        boxed: 0,
        at: (3, 1),
        cols: (1, 2),
        rows: (0, 1),
    },
    Reg {
        name: "bottom-left",
        boxed: 0,
        at: (1, 3),
        cols: (0, 1),
        rows: (1, 2),
    },
    Reg {
        name: "bottom-right",
        boxed: 0,
        at: (3, 3),
        cols: (1, 2),
        rows: (1, 2),
    },
    Reg {
        name: "left",
        boxed: 1,
        at: (1, 2),
        cols: (0, 1),
        rows: (0, 2),
    },
    Reg {
        name: "right",
        boxed: 1,
        at: (3, 2),
        cols: (1, 2),
        rows: (0, 2),
    },
    Reg {
        name: "top",
        boxed: 2,
        at: (2, 1),
        cols: (0, 2),
        rows: (0, 1),
    },
    Reg {
        name: "bottom",
        boxed: 2,
        at: (2, 3),
        cols: (0, 2),
        rows: (1, 2),
    },
];

fn describe_environment() {
    let ver = std::process::Command::new("cmd")
        .args(["/c", "ver"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    println!("E2E os: {ver}");
}

fn describe_displays(rig: &Rig) {
    println!("E2E display count: {}", rig.displays.len());
    for (i, d) in rig.displays.iter().enumerate() {
        println!(
            "E2E display {i}: rect {},{} {}x{}, work {}, scale {} percent (dpi {}){}",
            d.x,
            d.y,
            d.width,
            d.height,
            rect_str(d.work),
            scale_percent(d.dpi),
            d.dpi,
            if d.primary { ", primary" } else { "" }
        );
    }
}

#[test]
#[ignore = "drives the real desktop with simulated mouse input"]
fn e2e_displays_report() {
    let rig = Rig::new();
    describe_environment();
    describe_displays(&rig);
    for r in foreign_topmost_all(true) {
        println!("E2E foreign always-on-top window: {}", rect_str(r));
    }
}

#[test]
#[ignore = "drives the real desktop with simulated mouse input"]
fn e2e_regions_on_every_display() {
    let rig = Rig::new();
    describe_displays(&rig);
    for d in 0..rig.displays.len() {
        for r in &REGS {
            rig.region_case(Kind::Normal, d, r, false);
        }
    }
    rig.finish();
}

#[test]
#[ignore = "drives the real desktop with simulated mouse input"]
fn e2e_thick_frame_window() {
    let rig = Rig::new();
    for r in &REGS {
        rig.region_case(Kind::Thick, 0, r, false);
    }
    rig.finish();
}

#[test]
#[ignore = "drives the real desktop with simulated mouse input"]
fn e2e_maximized_window() {
    let rig = Rig::new();
    rig.region_case(Kind::Normal, 0, &REGS[4], true);
    rig.region_case(Kind::Normal, 0, &REGS[3], true);
    rig.finish();
}

#[test]
#[ignore = "drives the real desktop with simulated mouse input"]
fn e2e_drop_outside_and_escape() {
    let rig = Rig::new();
    for d in 0..rig.displays.len() {
        rig.outside_case(d);
        rig.escape_case(d);
    }
    rig.finish();
}

#[test]
#[ignore = "drives the real desktop with simulated mouse input"]
fn e2e_resize_and_click() {
    let rig = Rig::new();
    rig.resize_case(0, HTRIGHT, "right edge", (70, 0));
    rig.resize_case(0, HTLEFT, "left edge", (-70, 0));
    rig.resize_case(0, HTTOP, "top edge", (0, -60));
    rig.resize_case(0, HTBOTTOM, "bottom edge", (0, 60));
    rig.resize_case(0, HTBOTTOMRIGHT, "bottom-right corner", (60, 40));
    rig.click_case(0);
    rig.finish();
}

#[test]
#[ignore = "drives the real desktop with simulated mouse input"]
fn e2e_display_button_and_bottom_flip() {
    let rig = Rig::new();
    for d in 0..rig.displays.len() {
        rig.button_case(d);
        rig.bottom_case(d);
    }
    rig.finish();
}

/// Needs two displays; skipped with a note on a machine with one.
#[test]
#[ignore = "drives the real desktop with simulated mouse input"]
fn e2e_display_buttons() {
    let rig = Rig::new();
    let n = rig.displays.len();
    if n < 2 {
        println!("E2E | SKIPPED | display buttons | only one display is connected");
        return;
    }
    for to in 0..n {
        rig.display_button_case((to + 1) % n, to);
    }
    rig.finish();
}

/// One display: the drawing path on the real desktop, without a drag. The badge
/// is drawn on a surface and read back from the composed screen, lit and idle.
#[test]
#[ignore = "drives the real desktop with simulated mouse input"]
fn e2e_badge_and_panel_draw_on_the_display() {
    use displaywise_platform::overlay::{draw_badge, draw_panel, pump_messages, Surface};
    use displaywise_platform::panel_render::{badge_surface, PanelView};
    let rig = Rig::new();
    let d = &rig.displays[0];
    let theme = rig.theme();
    let area = d.panel_area(1);
    let badge = model::badge_rect(&area);
    let s = Surface::new("DisplayWise badge").expect("surface");
    for (lit, want) in [(false, theme.badge_text), (true, theme.accent)] {
        draw_badge(&s, badge, 1, lit, d.dpi, &theme).expect("draw");
        // Move the surface to its place: set_image positions it.
        s.show();
        pump_messages();
        thread::sleep(Duration::from_millis(250));
        let surface = badge_surface(badge, d.dpi);
        let seen = overlays(true);
        let found = seen.iter().any(|(_, r)| *r == surface);
        // A point of the badge body away from the numeral: its top left inside corner.
        let m = displaywise_platform::panel_render::badge_margin(d.dpi);
        let p = screen_rgb(
            surface.left + m + 10 * d.dpi as i32 / 96,
            surface.top + m + 10 * d.dpi as i32 / 96,
        );
        let ok = if lit {
            close_to(p, want, 30)
        } else {
            // The idle badge is the light card colour (or the dark one) blended with the desktop.
            let light = theme.badge_text.r < 128;
            if light {
                p.0 > 150
            } else {
                p.0 < 100
            }
        };
        rig.record(
            if lit { "badge lit" } else { "badge idle" },
            found && ok,
            format!("window at the badge rectangle {found}, colour {p:?} as expected {ok}"),
        );
    }
    drop(s);
    let g = model::panel_geometry(
        &[area],
        (d.work.left + 600, d.work.top + 300),
        PxRect::from_size(d.work.left + 300, d.work.top + 300, 600, 400),
    )
    .unwrap();
    let p = Surface::new("DisplayWise panel").expect("surface");
    draw_panel(
        &p,
        &g,
        &PanelView {
            numbers: vec![1],
            target: 0,
            hot: Some(model::Hit::Region(model::Region::Right)),
        },
        &theme,
    )
    .expect("draw");
    p.show();
    pump_messages();
    thread::sleep(Duration::from_millis(250));
    let cell = g.region_cell(model::Region::Right);
    let hot = screen_rgb(
        cell.left + cell.width() / 2 + 3,
        (cell.top + cell.bottom) / 2,
    );
    let idle_cell = g.region_cell(model::Region::Left);
    let idle = screen_rgb(
        idle_cell.left + idle_cell.width() / 2 - 3,
        (idle_cell.top + idle_cell.bottom) / 2,
    );
    rig.record(
        "panel draws the hot region",
        close_to(hot, theme.accent, 36) && !close_to(idle, theme.accent, 36),
        format!("hot {hot:?} idle {idle:?}"),
    );
    drop(p);
    // A preview over a test window lets a click through to the window.
    {
        use displaywise_platform::overlay::draw_preview;
        arm();
        rig.refresh_hazards();
        let win = Win::open(Kind::Normal, rig.start_rect(0));
        thread::sleep(Duration::from_millis(250));
        rig.activate(&win);
        let frame = win.visible();
        let rect = PxRect::from_size(
            frame.left + 40,
            frame.top + 60,
            (frame.width() - 80) as u32,
            (frame.height() - 100) as u32,
        );
        let pv = Surface::new("DisplayWise preview").expect("surface");
        draw_preview(&pv, rect, d.dpi, &theme).expect("draw");
        pv.show();
        pump_messages();
        thread::sleep(Duration::from_millis(250));
        let (cx, cy) = center(rect);
        let tinted = !close_to(
            screen_rgb(cx, cy),
            displaywise_platform::raster::Color::rgb(255, 255, 255),
            3,
        );
        // SAFETY: a read.
        let fg_ok = unsafe { GetForegroundWindow() } == win.h();
        let under_is_window = window_at(cx, cy) == win.h();
        let clicks = rig.click_through(&win);
        drop(pv);
        rig.record(
            "preview is click-through and takes no focus",
            tinted && fg_ok && under_is_window && clicks,
            format!(
                "preview {} tinted {tinted} | window under the preview centre is the test window {under_is_window} | foreground kept {fg_ok} | click reaches window {clicks}",
                rect_str(rect)
            ),
        );
        rig.need_fg.set(false);
        disarm();
    }
    let (idle_ok, detail) = rig.idle_clean();
    rig.record("surfaces removed", idle_ok, detail);
    rig.finish();
}
