//! The native toast window (Windows): one layered, top-most window without a
//! taskbar entry that never takes the focus (`WS_EX_NOACTIVATE`, and
//! `MA_NOACTIVATE` on a click). It shows the [`Stack`] drawn by
//! [`crate::toast_draw`] with per-pixel alpha in the bottom right of the
//! work area of the display under the cursor, and reports a pressed action
//! button to the handler the app set.
//!
//! The window belongs to one thread started with the first toast. A
//! keyboard never reaches a window that is never active, so Esc works only
//! if the system gives it the keyboard; the close button is the way to
//! close an error toast.
//!
//! The window serves the tree of [`crate::toast_a11y`] through the AccessKit
//! Windows adapter, so a screen reader announces a new toast politely (an
//! error assertively) and can press its buttons.

use crate::geometry::PxRect;
use crate::icons;
use crate::overlay::{text_line, update_layered};
use crate::raster::Mask;
use crate::theme::{Preferences, Theme};
use crate::toast::{card_layout, stack_rects, CardLayout, Part, Stack, ToastHandler, ToastSpec};
use crate::toast_a11y;
use crate::toast_draw::{render_stack, CardDraw};
use crate::tokens::typography;
use crate::windows_theme::WindowsValues;
use crate::{Platform, PlatformError, Result};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_ESCAPE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, GetWindowLongPtrW, KillTimer,
    LoadCursorW, PeekMessageW, PostMessageW, PostThreadMessageW, RegisterClassW, SetTimer,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, TranslateMessage, CREATESTRUCTW, GWLP_USERDATA,
    HWND_TOPMOST, IDC_ARROW, MSG, PM_NOREMOVE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_HIDE,
    SW_SHOWNOACTIVATE, WM_APP, WM_GETOBJECT, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_NCCREATE, WM_TIMER, WNDCLASSW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

/// Window class of the toast window.
pub const CLASS_NAME_TEXT: &str = "DisplayWiseToast";
const CLASS_NAME: PCWSTR = w!("DisplayWiseToast");
const FRAME_TIMER: usize = 1;
const TIMEOUT_TIMER: usize = 2;
const FRAME_MS: u32 = 16;
const WM_MOUSELEAVE: u32 = 0x02A3;
/// `MA_NOACTIVATE`: a click does not activate the window.
const MA_NOACTIVATE: isize = 3;
/// A request from assistive technology waits in the channel.
const WM_A11Y_ACTION: u32 = WM_APP + 1;

enum Cmd {
    Show(ToastSpec),
    Avoid(Option<PxRect>),
    Handler(ToastHandler),
}

struct Host {
    commands: Sender<Cmd>,
    thread_id: AtomicU32,
}

static HOST: OnceLock<Mutex<Option<&'static Host>>> = OnceLock::new();

fn host() -> Result<&'static Host> {
    let cell = HOST.get_or_init(|| Mutex::new(None));
    let mut guard = cell.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(h) = *guard {
        return Ok(h);
    }
    let (commands, rx) = channel();
    let host: &'static Host = Box::leak(Box::new(Host {
        commands,
        thread_id: AtomicU32::new(0),
    }));
    let (ready_tx, ready_rx) = channel();
    std::thread::Builder::new()
        .name("displaywise-toasts".to_owned())
        .spawn(move || thread_main(rx, host, ready_tx))
        .map_err(|e| PlatformError::Os(format!("toast thread not started: {e}")))?;
    match ready_rx.recv() {
        Ok(Ok(())) => {
            *guard = Some(host);
            Ok(host)
        }
        Ok(Err(e)) => Err(e),
        Err(_) => Err(PlatformError::Os("toast thread ended at start".into())),
    }
}

fn send(cmd: Cmd) -> Result<()> {
    let h = host()?;
    h.commands
        .send(cmd)
        .map_err(|_| PlatformError::Os("toast thread is gone".into()))?;
    let id = h.thread_id.load(Ordering::SeqCst);
    // SAFETY: posts a thread message to the toast thread.
    let _ = unsafe { PostThreadMessageW(id, WM_APP, WPARAM(0), LPARAM(0)) };
    Ok(())
}

/// Shows a toast; starts the toast thread the first time.
pub fn show(spec: ToastSpec) -> Result<()> {
    send(Cmd::Show(spec))
}

/// Keeps the stack above this rectangle (the open quick panel), or not.
pub fn set_avoid(rect: Option<PxRect>) {
    // no thread is started only to hear that nothing is in the way
    let running = HOST
        .get()
        .is_some_and(|c| c.lock().map(|g| g.is_some()).unwrap_or(false));
    if running || rect.is_some() {
        let _ = send(Cmd::Avoid(rect));
    }
}
/// Sets who hears about pressed action buttons.
pub fn set_handler(handler: ToastHandler) {
    let _ = send(Cmd::Handler(handler));
}

struct State {
    hwnd: HWND,
    stack: Stack,
    clock: Instant,
    theme: Theme,
    dpi: u32,
    work: PxRect,
    avoid: Option<PxRect>,
    handler: Option<ToastHandler>,
    layouts: HashMap<u64, CardLayout>,
    /// Card rectangles on screen this frame, with the slide offset.
    placed: Vec<(u64, PxRect)>,
    surface: PxRect,
    shown: bool,
    animating: bool,
    tracking: bool,
    pressed: Option<u64>,
    texts: RefCell<HashMap<(String, i32, u16), Mask>>,
    a11y: Option<accesskit_windows::Adapter>,
    a11y_tx: Sender<accesskit::ActionRequest>,
    a11y_rx: Receiver<accesskit::ActionRequest>,
}

impl State {
    fn now(&self) -> u64 {
        self.clock.elapsed().as_millis() as u64
    }
}

fn thread_main(commands: Receiver<Cmd>, host: &'static Host, ready: Sender<Result<()>>) {
    // SAFETY: registers a class, creates one window and runs the message
    // loop of this thread.
    unsafe {
        let hinstance = GetModuleHandleW(None).unwrap_or_default();
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: hinstance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        RegisterClassW(&class);
        let mut probe = MSG::default();
        let _ = PeekMessageW(&mut probe, None, 0, 0, PM_NOREMOVE);
        host.thread_id.store(GetCurrentThreadId(), Ordering::SeqCst);
        let (a11y_tx, a11y_rx) = channel();
        let mut state = Box::new(State {
            hwnd: HWND::default(),
            stack: Stack::new(false),
            clock: Instant::now(),
            theme: Theme::LIGHT,
            dpi: 96,
            work: PxRect::from_size(0, 0, 0, 0),
            avoid: None,
            handler: None,
            layouts: HashMap::new(),
            placed: Vec::new(),
            surface: PxRect::from_size(0, 0, 0, 0),
            shown: false,
            animating: false,
            tracking: false,
            pressed: None,
            texts: RefCell::default(),
            a11y: None,
            a11y_tx,
            a11y_rx,
        });
        let ptr: *mut State = &mut *state;
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            CLASS_NAME,
            w!("DisplayWise notification"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(hinstance.into()),
            Some(ptr as *const std::ffi::c_void),
        );
        match hwnd {
            Ok(h) => {
                (*ptr).hwnd = h;
                // created before any WM_GETOBJECT, as the adapter asks
                (*ptr).a11y = Some(accesskit_windows::Adapter::new(
                    accesskit_windows::HWND(h.0),
                    false,
                    Actions {
                        tx: (*ptr).a11y_tx.clone(),
                        hwnd: h.0 as isize,
                    },
                ));
            }
            Err(e) => {
                let _ = ready.send(Err(PlatformError::Os(format!("toast window: {e}"))));
                return;
            }
        }
        let _ = ready.send(Ok(()));
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            if msg.message == WM_APP && msg.hwnd.is_invalid() {
                while let Ok(cmd) = commands.try_recv() {
                    command(&mut *ptr, cmd);
                }
                present(&mut *ptr);
            } else {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}

fn command(s: &mut State, cmd: Cmd) {
    match cmd {
        Cmd::Handler(h) => s.handler = Some(h),
        Cmd::Avoid(rect) => s.avoid = rect,
        Cmd::Show(spec) => {
            let now = s.now();
            s.stack.tick(now);
            if s.stack.is_empty() {
                // a new stack: the display under the cursor and the theme now
                s.theme = Theme::resolve(Preferences::default(), &WindowsValues);
                s.stack.set_reduced(s.theme.reduced_motion);
                if let Some((work, dpi)) = cursor_work_area() {
                    s.work = work;
                    s.dpi = dpi;
                }
                s.layouts.clear();
            }
            s.stack.push(spec, now);
        }
    }
}

/// The work area and DPI of the display under the cursor (else the primary).
fn cursor_work_area() -> Option<(PxRect, u32)> {
    let p = crate::WindowsPlatform;
    let displays = p.displays().ok()?;
    let (x, y) = p.cursor_position().unwrap_or((0, 0));
    let d = displays
        .iter()
        .find(|d| PxRect::from_size(d.x, d.y, d.width, d.height).contains(x, y))
        .or_else(|| displays.iter().find(|d| d.primary))
        .or(displays.first())?;
    Some((d.work, d.dpi))
}

/// Runs the timers, draws the stack and shows or hides the window, then
/// hands the new tree to the accessibility adapter.
fn present(s: &mut State) {
    draw(s);
    a11y_update(s);
}

/// Hands the first full tree to the adapter.
struct Activation(Option<accesskit::TreeUpdate>);

impl accesskit::ActivationHandler for Activation {
    fn request_initial_tree(&mut self) -> Option<accesskit::TreeUpdate> {
        self.0.take()
    }
}

/// Queues requests from assistive technology for the toast thread.
struct Actions {
    tx: Sender<accesskit::ActionRequest>,
    hwnd: isize,
}

impl accesskit::ActionHandler for Actions {
    fn do_action(&mut self, request: accesskit::ActionRequest) {
        if self.tx.send(request).is_ok() {
            // SAFETY: posts a message to the toast window; it may be gone.
            let _ = unsafe {
                PostMessageW(
                    Some(HWND(self.hwnd as *mut _)),
                    WM_A11Y_ACTION,
                    WPARAM(0),
                    LPARAM(0),
                )
            };
        }
    }
}

fn a11y_tree(s: &State) -> accesskit::TreeUpdate {
    toast_a11y::tree(&s.stack, &s.placed, &s.layouts, s.surface)
}

/// Sends the current tree to the adapter when a client uses it; a new toast
/// node with a live setting is announced.
fn a11y_update(s: &mut State) {
    let Some(mut adapter) = s.a11y.take() else {
        return;
    };
    let tree = a11y_tree(s);
    let events = adapter.update_if_active(|| tree);
    s.a11y = Some(adapter);
    if let Some(events) = events {
        events.raise();
    }
}

/// Presses the buttons assistive technology asked for.
fn a11y_actions(s: &mut State) {
    while let Ok(request) = s.a11y_rx.try_recv() {
        if request.action != accesskit::Action::Click {
            continue;
        }
        let Some((id, part)) = toast_a11y::part_for(request.target_node) else {
            continue;
        };
        let now = s.now();
        s.stack.press(id, part);
        let action = s.stack.release(id, Some(part), now);
        present(s);
        if let (Some(action), Some(handler)) = (action, s.handler.clone()) {
            handler(action);
        }
    }
}

/// Runs the timers, draws the stack and shows or hides the window.
fn draw(s: &mut State) {
    let now = s.now();
    s.stack.tick(now);
    if s.stack.is_empty() {
        if s.shown {
            // SAFETY: our own window and timers.
            unsafe {
                let _ = ShowWindow(s.hwnd, SW_HIDE);
                let _ = KillTimer(Some(s.hwnd), FRAME_TIMER);
                let _ = KillTimer(Some(s.hwnd), TIMEOUT_TIMER);
            }
            s.shown = false;
            s.animating = false;
        }
        s.placed.clear();
        return;
    }
    let dpi = s.dpi;
    let texts = &s.texts;
    let text = |t: &str, px: i32, weight: u16| -> Mask {
        let mut cache = texts.borrow_mut();
        if cache.len() > 256 {
            cache.clear();
        }
        cache
            .entry((t.to_owned(), px, weight))
            .or_insert_with(|| text_line(t, px, weight))
            .clone()
    };
    let icon = |name: &str, px: u32| icons::rasterize(name, px);
    for t in s.stack.toasts() {
        s.layouts.entry(t.id).or_insert_with(|| {
            let label_px = t.spec.action.as_ref().map_or(0, |(label, _)| {
                let size = crate::geometry::logical_to_physical(typography::BODY.size, dpi);
                text(label, size, typography::BODY.weight).width as i32
            });
            card_layout(&t.spec, dpi, label_px)
        });
    }
    let heights: Vec<i32> = s
        .stack
        .toasts()
        .iter()
        .map(|t| s.layouts[&t.id].height)
        .collect();
    let rects = stack_rects(&heights, s.work, dpi, s.avoid);
    let cards: Vec<CardDraw> = s
        .stack
        .toasts()
        .iter()
        .zip(&rects)
        .map(|(t, rect)| {
            let (opacity, offset) = s.stack.motion(t, now);
            CardDraw {
                spec: t.spec.clone(),
                layout: s.layouts[&t.id],
                rect: *rect,
                opacity,
                offset,
                hover: t.hover,
                pressed: t.pressed,
            }
        })
        .collect();
    s.placed = cards
        .iter()
        .zip(s.stack.toasts())
        .map(|(c, t)| {
            let dy = crate::geometry::logical_to_physical(c.offset, dpi);
            (
                t.id,
                PxRect {
                    top: c.rect.top + dy,
                    bottom: c.rect.bottom + dy,
                    ..c.rect
                },
            )
        })
        .collect();
    let Some((canvas, surface)) = render_stack(&cards, &s.theme, dpi, &text, &icon) else {
        return;
    };
    s.surface = surface;
    if let Err(e) = update_layered(s.hwnd, surface, &canvas, 255) {
        eprintln!("toast: {e}");
    }
    // SAFETY: our own window and timers.
    unsafe {
        if !s.shown {
            let _ = ShowWindow(s.hwnd, SW_SHOWNOACTIVATE);
            s.shown = true;
        }
        let _ = SetWindowPos(
            s.hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
        let moving = s.stack.animating(now);
        if moving != s.animating {
            s.animating = moving;
            if moving {
                SetTimer(Some(s.hwnd), FRAME_TIMER, FRAME_MS, None);
            } else {
                let _ = KillTimer(Some(s.hwnd), FRAME_TIMER);
            }
        }
        match s.stack.next_timeout() {
            Some(ms) => {
                SetTimer(Some(s.hwnd), TIMEOUT_TIMER, (ms as u32).max(FRAME_MS), None);
            }
            None => {
                let _ = KillTimer(Some(s.hwnd), TIMEOUT_TIMER);
            }
        }
    }
}

/// The toast and part at a client position.
fn hit(s: &State, x: i32, y: i32) -> (Option<u64>, Option<Part>) {
    let (sx, sy) = (x + s.surface.left, y + s.surface.top);
    for (id, r) in &s.placed {
        if r.contains(sx, sy) {
            let part = s
                .layouts
                .get(id)
                .and_then(|l| l.hit(sx - r.left, sy - r.top));
            return (Some(*id), part);
        }
    }
    (None, None)
}

fn x_of(lparam: LPARAM) -> i32 {
    (lparam.0 & 0xffff) as u16 as i16 as i32
}

fn y_of(lparam: LPARAM) -> i32 {
    ((lparam.0 >> 16) & 0xffff) as u16 as i16 as i32
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_NCCREATE {
        let create = &*(lparam.0 as *const CREATESTRUCTW);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, create.lpCreateParams as isize);
        return DefWindowProcW(hwnd, message, wparam, lparam);
    }
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, message, wparam, lparam);
    }
    let s = &mut *ptr;
    match message {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE),
        WM_GETOBJECT => {
            // the adapter is taken out while it answers, so a nested
            // WM_GETOBJECT goes to the default handling
            let Some(mut adapter) = s.a11y.take() else {
                return DefWindowProcW(hwnd, message, wparam, lparam);
            };
            let mut activation = Activation(Some(a11y_tree(s)));
            let result = adapter.handle_wm_getobject(
                accesskit_windows::WPARAM(wparam.0),
                accesskit_windows::LPARAM(lparam.0),
                &mut activation,
            );
            s.a11y = Some(adapter);
            match result {
                Some(r) => {
                    let r: accesskit_windows::LRESULT = r.into();
                    LRESULT(r.0)
                }
                None => DefWindowProcW(hwnd, message, wparam, lparam),
            }
        }
        WM_A11Y_ACTION => {
            a11y_actions(s);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            if !s.tracking {
                let mut track = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                s.tracking = TrackMouseEvent(&mut track).is_ok();
            }
            let (id, part) = hit(s, x_of(lparam), y_of(lparam));
            let now = s.now();
            if s.stack.hover(id, part, now) {
                present(s);
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            s.tracking = false;
            let now = s.now();
            if s.stack.hover(None, None, now) {
                present(s);
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            if let (Some(id), Some(part)) = hit(s, x_of(lparam), y_of(lparam)) {
                s.stack.press(id, part);
                s.pressed = Some(id);
                let _ = SetCapture(hwnd);
                present(s);
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let _ = ReleaseCapture();
            if let Some(id) = s.pressed.take() {
                let (over, part) = hit(s, x_of(lparam), y_of(lparam));
                let part = if over == Some(id) { part } else { None };
                let now = s.now();
                let action = s.stack.release(id, part, now);
                present(s);
                if let (Some(action), Some(handler)) = (action, s.handler.clone()) {
                    handler(action);
                }
            }
            LRESULT(0)
        }
        WM_KEYDOWN if wparam.0 as u16 == VK_ESCAPE.0 => {
            let now = s.now();
            s.stack.escape(now);
            present(s);
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == FRAME_TIMER || wparam.0 == TIMEOUT_TIMER => {
            present(s);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}
