//! The quick panel window (Windows).
//!
//! A native popup window on its own thread draws a [`PanelView`] and reports
//! presses. The mouse and the touch (pointer) messages call the same two
//! functions, `press` and `release`, which use [`panel_layout::hit`].
//! The same thread registers the global hotkey, because a hotkey belongs to
//! the thread that registered it.

use crate::geometry::{logical_to_physical, PxRect};
use crate::hotkey::Hotkey;
use crate::panel_layout::{
    fit_label, hit, layout, ItemState, LabelFit, Layout, PanelItem, PanelView, LABEL_MIN_PT,
    LABEL_PT,
};
use crate::{PlatformError, Result};
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreatePen,
    CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, EndPaint, FillRect, GetStockObject,
    InvalidateRect, RoundRect, ScreenToClient, SelectObject, SetBkMode, SetTextColor, HGDIOBJ,
    NULL_BRUSH, PAINTSTRUCT, PS_SOLID, SRCCOPY, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, RegisterHotKey, ReleaseCapture, SetCapture, SetFocus, UnregisterHotKey,
    HOT_KEY_MODIFIERS, VK_ESCAPE, VK_LBUTTON,
};
use windows::Win32::UI::Input::Pointer::{GetPointerInfo, GetPointerType, POINTER_INFO};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos,
    GetForegroundWindow, GetMessageW, GetWindowLongPtrW, KillTimer, LoadCursorW,
    PostThreadMessageW, RegisterClassW, SetForegroundWindow, SetTimer, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, TranslateMessage, CREATESTRUCTW, CS_HREDRAW, CS_VREDRAW,
    GWLP_USERDATA, HWND_TOPMOST, IDC_ARROW, MSG, SWP_NOACTIVATE, SW_HIDE, SW_SHOW, WM_ACTIVATE,
    WM_APP, WM_CLOSE, WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND, WM_HOTKEY, WM_KEYDOWN,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCCREATE, WM_PAINT, WM_POINTERDOWN,
    WM_POINTERUP, WM_TIMER, WNDCLASSW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

/// Why the panel window went away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseReason {
    /// The Esc key was pressed on the panel.
    Escape,
    /// Another window became the foreground window.
    FocusLost,
    /// A mouse button was pressed outside the panel.
    ClickOutside,
    /// The window was asked to close.
    Requested,
}

/// What the panel thread reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PanelEvent {
    /// A button was pressed and released.
    Click(PanelItem),
    /// The window closed by itself.
    Closed(CloseReason),
    /// The global hotkey was pressed.
    Hotkey,
    /// The hotkey is registered.
    HotkeyRegistered,
    /// The hotkey could not be registered; the text says why.
    HotkeyFailed(String),
}

enum Cmd {
    Show(PanelView, PxRect, u32),
    Update(PanelView, PxRect),
    Conceal(bool),
    Hide,
    SetHotkey(Option<Hotkey>),
    Stop,
}

#[derive(Default)]
struct Shared {
    hwnd: AtomicIsize,
    thread_id: AtomicU32,
}

/// Handle of the panel thread. Dropping it closes the panel and the thread.
pub struct PanelHost {
    shared: Arc<Shared>,
    commands: Sender<Cmd>,
    thread: Option<JoinHandle<()>>,
}

const CLASS_NAME: PCWSTR = w!("DisplayWiseQuickPanel");
const HOTKEY_ID: i32 = 1;
const OUTSIDE_TIMER: usize = 1;
const MOD_NOREPEAT: u32 = 0x4000;

struct State {
    events: Sender<PanelEvent>,
    hwnd: HWND,
    view: PanelView,
    layout: Layout,
    dpi: u32,
    hover: Option<PanelItem>,
    pressed: Option<PanelItem>,
    concealed: bool,
    hotkey_registered: bool,
}

impl PanelHost {
    /// Starts the panel thread. Nothing is shown until [`PanelHost::show`].
    pub fn start() -> Result<(PanelHost, Receiver<PanelEvent>)> {
        let shared = Arc::new(Shared::default());
        let (commands, command_rx) = channel();
        let (events, event_rx) = channel();
        let (ready_tx, ready_rx) = channel();
        let thread_shared = Arc::clone(&shared);
        let thread = std::thread::Builder::new()
            .name("displaywise-panel".to_owned())
            .spawn(move || thread_main(command_rx, events, thread_shared, ready_tx))
            .map_err(|e| PlatformError::Os(format!("panel thread not started: {e}")))?;
        match ready_rx.recv() {
            Ok(Ok(())) => Ok((
                PanelHost {
                    shared,
                    commands,
                    thread: Some(thread),
                },
                event_rx,
            )),
            Ok(Err(e)) => Err(e),
            Err(_) => Err(PlatformError::Os("panel thread ended at start".into())),
        }
    }

    fn send(&self, cmd: Cmd) {
        if self.commands.send(cmd).is_ok() {
            self.wake();
        }
    }

    fn wake(&self) {
        let id = self.shared.thread_id.load(Ordering::SeqCst);
        if id != 0 {
            // SAFETY: posts a thread message to the panel thread.
            let _ = unsafe { PostThreadMessageW(id, WM_APP, WPARAM(0), LPARAM(0)) };
        }
    }

    /// Opens the panel at `rect` (physical pixels) for a display of `dpi`
    /// and makes it the foreground window.
    pub fn show(&self, view: PanelView, rect: PxRect, dpi: u32) {
        self.send(Cmd::Show(view, rect, dpi));
    }

    /// Replaces the content and moves the window to `rect`, without focus.
    pub fn update(&self, view: PanelView, rect: PxRect) {
        self.send(Cmd::Update(view, rect));
    }

    /// Hides the window without closing it (true), or shows it again (false).
    pub fn conceal(&self, hidden: bool) {
        self.send(Cmd::Conceal(hidden));
    }

    /// Closes the window; no event is sent.
    pub fn hide(&self) {
        self.send(Cmd::Hide);
    }

    /// Registers the global hotkey, or removes it with `None`.
    pub fn set_hotkey(&self, hotkey: Option<Hotkey>) {
        self.send(Cmd::SetHotkey(hotkey));
    }

    /// The window handle while the panel is open.
    pub fn window(&self) -> Option<isize> {
        match self.shared.hwnd.load(Ordering::SeqCst) {
            0 => None,
            h => Some(h),
        }
    }
}

impl Drop for PanelHost {
    fn drop(&mut self) {
        self.send(Cmd::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn colour(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF(u32::from(r) | u32::from(g) << 8 | u32::from(b) << 16)
}

fn thread_main(
    commands: Receiver<Cmd>,
    events: Sender<PanelEvent>,
    shared: Arc<Shared>,
    ready: Sender<Result<()>>,
) {
    // SAFETY: registers a class and runs the message loop of this thread.
    unsafe {
        let hinstance = GetModuleHandleW(None).unwrap_or_default();
        let class = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(window_proc),
            hInstance: hinstance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        // a second registration (a restarted panel) fails harmlessly
        RegisterClassW(&class);
        // make sure the thread has a message queue before anyone posts to it
        let mut probe = MSG::default();
        let _ = windows::Win32::UI::WindowsAndMessaging::PeekMessageW(
            &mut probe,
            None,
            0,
            0,
            windows::Win32::UI::WindowsAndMessaging::PM_NOREMOVE,
        );
        shared
            .thread_id
            .store(GetCurrentThreadId(), Ordering::SeqCst);
        let _ = ready.send(Ok(()));

        let mut state = Box::new(State {
            events,
            hwnd: HWND::default(),
            view: PanelView::default(),
            layout: layout(&PanelView::default(), 96),
            dpi: 96,
            hover: None,
            pressed: None,
            concealed: false,
            hotkey_registered: false,
        });
        let state_ptr: *mut State = &mut *state;
        let mut msg = MSG::default();
        'run: while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            match msg.message {
                WM_APP => {
                    while let Ok(cmd) = commands.try_recv() {
                        if !run_command(state_ptr, &shared, cmd, hinstance.0 as isize) {
                            break 'run;
                        }
                    }
                }
                WM_HOTKEY => {
                    let _ = (*state_ptr).events.send(PanelEvent::Hotkey);
                }
                _ => {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
        destroy(state_ptr, &shared);
        if (*state_ptr).hotkey_registered {
            let _ = UnregisterHotKey(None, HOTKEY_ID);
        }
    }
}

/// Runs one command; false when the thread must end.
///
/// # Safety
/// `state` points at the state owned by the panel thread.
unsafe fn run_command(state: *mut State, shared: &Shared, cmd: Cmd, hinstance: isize) -> bool {
    match cmd {
        Cmd::Stop => return false,
        Cmd::Show(view, rect, dpi) => {
            destroy(state, shared);
            let s = &mut *state;
            s.layout = layout(&view, dpi);
            s.view = view;
            s.dpi = dpi;
            s.hover = None;
            s.pressed = None;
            s.concealed = false;
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                CLASS_NAME,
                w!("DisplayWise quick panel"),
                WS_POPUP,
                rect.left,
                rect.top,
                rect.width(),
                rect.height(),
                None,
                None,
                Some(windows::Win32::Foundation::HINSTANCE(hinstance as *mut _)),
                Some(state as *const std::ffi::c_void),
            );
            if let Ok(hwnd) = hwnd {
                (*state).hwnd = hwnd;
                shared.hwnd.store(hwnd.0 as isize, Ordering::SeqCst);
                // the window may start on another scale than the display it is
                // meant for; place it again at the exact rectangle
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_TOPMOST),
                    rect.left,
                    rect.top,
                    rect.width(),
                    rect.height(),
                    SWP_NOACTIVATE,
                );
                let _ = ShowWindow(hwnd, SW_SHOW);
                let _ = SetForegroundWindow(hwnd);
                let _ = SetFocus(Some(hwnd));
                SetTimer(Some(hwnd), OUTSIDE_TIMER, 100, None);
            }
        }
        Cmd::Update(view, rect) => {
            let s = &mut *state;
            s.layout = layout(&view, s.dpi);
            s.view = view;
            if !s.hwnd.is_invalid() {
                let _ = SetWindowPos(
                    s.hwnd,
                    Some(HWND_TOPMOST),
                    rect.left,
                    rect.top,
                    rect.width(),
                    rect.height(),
                    SWP_NOACTIVATE,
                );
                let _ = InvalidateRect(Some(s.hwnd), None, false);
            }
        }
        Cmd::Conceal(hidden) => {
            let s = &mut *state;
            if !s.hwnd.is_invalid() {
                s.concealed = hidden;
                if hidden {
                    let _ = ShowWindow(s.hwnd, SW_HIDE);
                } else {
                    let _ = ShowWindow(s.hwnd, SW_SHOW);
                    let _ = SetForegroundWindow(s.hwnd);
                }
            }
        }
        Cmd::Hide => destroy(state, shared),
        Cmd::SetHotkey(hotkey) => {
            let s = &mut *state;
            if s.hotkey_registered {
                let _ = UnregisterHotKey(None, HOTKEY_ID);
                s.hotkey_registered = false;
            }
            if let Some(h) = hotkey {
                let mods = HOT_KEY_MODIFIERS(h.modifiers() | MOD_NOREPEAT);
                match RegisterHotKey(None, HOTKEY_ID, mods, h.vk) {
                    Ok(()) => {
                        s.hotkey_registered = true;
                        let _ = s.events.send(PanelEvent::HotkeyRegistered);
                    }
                    Err(e) => {
                        let _ = s.events.send(PanelEvent::HotkeyFailed(format!(
                            "{} is taken by another program ({e})",
                            h.canonical()
                        )));
                    }
                }
            }
        }
    }
    true
}

/// Destroys the window when one exists.
///
/// # Safety
/// `state` points at the state owned by the panel thread.
unsafe fn destroy(state: *mut State, shared: &Shared) {
    // forget the handle first: destroying an active window sends a
    // deactivation, which must not be reported as a close by the user
    let hwnd = std::mem::take(&mut (*state).hwnd);
    if !hwnd.is_invalid() {
        let _ = DestroyWindow(hwnd);
    }
    shared.hwnd.store(0, Ordering::SeqCst);
}

fn x_of(lparam: LPARAM) -> i32 {
    (lparam.0 & 0xffff) as u16 as i16 as i32
}

fn y_of(lparam: LPARAM) -> i32 {
    ((lparam.0 >> 16) & 0xffff) as u16 as i16 as i32
}

/// A press at a client position: mouse and touch both come here.
fn press(state: &mut State, x: i32, y: i32) {
    state.pressed = hit(&state.layout, x, y);
    state.hover = state.pressed;
    repaint(state);
}

/// A release at a client position: a click when it lands on the pressed button.
fn release(state: &mut State, x: i32, y: i32) {
    let pressed = state.pressed.take();
    let released = hit(&state.layout, x, y);
    repaint(state);
    if let (Some(a), Some(b)) = (pressed, released) {
        if a == b {
            let _ = state.events.send(PanelEvent::Click(a));
        }
    }
}

fn repaint(state: &State) {
    // SAFETY: invalidates the window of this thread.
    unsafe {
        let _ = InvalidateRect(Some(state.hwnd), None, false);
    }
}

/// Reports the close reason and destroys the window.
unsafe fn close(state: &mut State, reason: CloseReason) {
    if state.hwnd.is_invalid() {
        return;
    }
    // forget the handle first so the deactivation that destroying an active
    // window causes is not reported as a second close
    let hwnd = std::mem::take(&mut state.hwnd);
    let _ = state.events.send(PanelEvent::Closed(reason));
    let _ = DestroyWindow(hwnd);
}

unsafe fn pointer_client_position(hwnd: HWND, wparam: WPARAM) -> Option<(i32, i32, bool)> {
    let id = (wparam.0 & 0xffff) as u32;
    let mut kind = Default::default();
    GetPointerType(id, &mut kind).ok()?;
    let mut info = POINTER_INFO::default();
    GetPointerInfo(id, &mut info).ok()?;
    let mut p = POINT {
        x: info.ptPixelLocation.x,
        y: info.ptPixelLocation.y,
    };
    let _ = ScreenToClient(hwnd, &mut p);
    // PT_MOUSE is 4: mice keep the legacy messages, touch and pen use these
    Some((p.x, p.y, kind.0 != 4))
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
    let state = &mut *ptr;
    match message {
        WM_ERASEBKGND => LRESULT(1),
        WM_DPICHANGED => LRESULT(0),
        WM_PAINT => {
            paint(hwnd, state);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let _ = SetCapture(hwnd);
            press(state, x_of(lparam), y_of(lparam));
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let _ = ReleaseCapture();
            release(state, x_of(lparam), y_of(lparam));
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let over = hit(&state.layout, x_of(lparam), y_of(lparam));
            if over != state.hover {
                state.hover = over;
                repaint(state);
            }
            LRESULT(0)
        }
        WM_POINTERDOWN | WM_POINTERUP => match pointer_client_position(hwnd, wparam) {
            Some((x, y, true)) => {
                if message == WM_POINTERDOWN {
                    press(state, x, y);
                } else {
                    release(state, x, y);
                }
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, message, wparam, lparam),
        },
        WM_KEYDOWN if wparam.0 == usize::from(VK_ESCAPE.0) => {
            close(state, CloseReason::Escape);
            LRESULT(0)
        }
        WM_ACTIVATE => {
            if (wparam.0 & 0xffff) == 0 && !state.concealed {
                close(state, CloseReason::FocusLost);
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, message, wparam, lparam)
        }
        WM_TIMER if wparam.0 == OUTSIDE_TIMER => {
            // a click outside while the panel is not the foreground window
            if !state.concealed && GetForegroundWindow() != hwnd {
                let down = GetAsyncKeyState(i32::from(VK_LBUTTON.0)) as u16 & 0x8000 != 0;
                let mut at = POINT::default();
                if down && GetCursorPos(&mut at).is_ok() {
                    let mut rect = RECT::default();
                    let _ = windows::Win32::UI::WindowsAndMessaging::GetWindowRect(hwnd, &mut rect);
                    let inside = at.x >= rect.left
                        && at.x < rect.right
                        && at.y >= rect.top
                        && at.y < rect.bottom;
                    if !inside {
                        close(state, CloseReason::ClickOutside);
                    }
                }
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            close(state, CloseReason::Requested);
            LRESULT(0)
        }
        WM_DESTROY => {
            let _ = KillTimer(Some(hwnd), OUTSIDE_TIMER);
            let _ = ReleaseCapture();
            state.hwnd = HWND::default();
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            DefWindowProcW(hwnd, message, wparam, lparam)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

unsafe fn text_out(dc: windows::Win32::Graphics::Gdi::HDC, text: &str, rect: PxRect, flags: u32) {
    let mut wide_text = wide(text);
    let mut r = RECT {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    };
    DrawTextW(
        dc,
        &mut wide_text,
        &mut r,
        windows::Win32::Graphics::Gdi::DRAW_TEXT_FORMAT(flags),
    );
}

/// The semibold system font of the panel labels, `px` pixels tall.
unsafe fn label_font(px: i32) -> windows::Win32::Graphics::Gdi::HFONT {
    CreateFontW(
        -px,
        0,
        0,
        0,
        600,
        0,
        0,
        0,
        windows::Win32::Graphics::Gdi::FONT_CHARSET(1),
        windows::Win32::Graphics::Gdi::FONT_OUTPUT_PRECISION(0),
        windows::Win32::Graphics::Gdi::FONT_CLIP_PRECISION(0),
        windows::Win32::Graphics::Gdi::FONT_QUALITY(5),
        0,
        w!("Segoe UI"),
    )
}

/// Width in pixels of a single line of text in the font selected into `dc`.
unsafe fn text_width(dc: windows::Win32::Graphics::Gdi::HDC, text: &str) -> i32 {
    let wide_text: Vec<u16> = text.encode_utf16().collect();
    let mut size = windows::Win32::Foundation::SIZE::default();
    let _ = windows::Win32::Graphics::Gdi::GetTextExtentPoint32W(dc, &wide_text, &mut size);
    size.cx
}

/// Width of a text at a label font size, measured on `dc`.
unsafe fn label_width(dc: windows::Win32::Graphics::Gdi::HDC, text: &str, px: i32) -> i32 {
    let f = label_font(px);
    let old = SelectObject(dc, f.into());
    let width = text_width(dc, text);
    SelectObject(dc, old);
    let _ = DeleteObject(f.into());
    width
}

/// Draws a button label centred in `rect`, as [`fit_label`] decides.
unsafe fn draw_label(
    dc: windows::Win32::Graphics::Gdi::HDC,
    text: &str,
    rect: PxRect,
    base_px: i32,
    min_px: i32,
    flags: u32,
) {
    let fit = fit_label(text, base_px, min_px, rect.width(), |t, px| {
        label_width(dc, t, px)
    });
    let size = match &fit {
        LabelFit::Line(px) | LabelFit::TwoLines(_, _, px) => *px,
    };
    let f = label_font(size);
    let old = SelectObject(dc, f.into());
    match &fit {
        LabelFit::Line(_) => text_out(dc, text, rect, flags),
        LabelFit::TwoLines(first, second, px) => {
            let line_h = (*px as f32 * 1.3).round() as i32;
            let mid = (rect.top + rect.bottom) / 2;
            let upper = PxRect {
                top: mid - line_h,
                bottom: mid,
                ..rect
            };
            let lower = PxRect {
                top: mid,
                bottom: mid + line_h,
                ..rect
            };
            text_out(dc, first, upper, flags);
            text_out(dc, second, lower, flags);
        }
    }
    SelectObject(dc, old);
    let _ = DeleteObject(f.into());
}

unsafe fn paint(hwnd: HWND, state: &State) {
    let mut ps = PAINTSTRUCT::default();
    let screen = BeginPaint(hwnd, &mut ps);
    let (w, h) = (state.layout.width, state.layout.height);
    let dc = CreateCompatibleDC(Some(screen));
    let bitmap = CreateCompatibleBitmap(screen, w, h);
    let old_bitmap = SelectObject(dc, bitmap.into());

    let background = CreateSolidBrush(colour(32, 33, 36));
    let whole = RECT {
        left: 0,
        top: 0,
        right: w,
        bottom: h,
    };
    FillRect(dc, &whole, background);
    let _ = DeleteObject(background.into());

    let px = |v: i32| logical_to_physical(v as f32, state.dpi);
    let font = label_font(px(LABEL_PT));
    let old_font = SelectObject(dc, font.into());
    SetBkMode(dc, TRANSPARENT);
    let center = 0x1 | 0x4 | 0x20 | 0x8000; // DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS
    let left = 0x20 | 0x4 | 0x8000; // DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS

    SetTextColor(dc, colour(160, 164, 172));
    for (rect, text) in &state.layout.headings {
        text_out(dc, text, *rect, left);
    }

    let radius = px(8);
    let null_brush = GetStockObject(NULL_BRUSH);
    for cell in &state.layout.cells {
        let item = cell.view.item;
        let pressed = state.pressed == Some(item);
        let hover = state.hover == Some(item);
        let (fill, text) = match (cell.view.state, pressed, hover) {
            (ItemState::Disabled, _, _) => (colour(44, 45, 48), colour(110, 112, 118)),
            (_, true, _) => (colour(30, 90, 180), colour(255, 255, 255)),
            (ItemState::Active, _, _) => (colour(47, 128, 237), colour(255, 255, 255)),
            (_, _, true) => (colour(78, 82, 92), colour(255, 255, 255)),
            _ => (colour(58, 60, 66), colour(240, 241, 243)),
        };
        let brush = CreateSolidBrush(fill);
        let pen = CreatePen(PS_SOLID, 1, colour(80, 83, 90));
        let old_brush = SelectObject(dc, brush.into());
        let old_pen = SelectObject(dc, pen.into());
        let r = cell.rect;
        let _ = RoundRect(dc, r.left, r.top, r.right, r.bottom, radius, radius);
        SelectObject(dc, old_pen);
        SelectObject(dc, old_brush);
        let _ = DeleteObject(brush.into());
        let _ = DeleteObject(pen.into());
        SetTextColor(dc, text);
        let inset = PxRect {
            left: r.left + px(4),
            top: r.top,
            right: r.right - px(4),
            bottom: r.bottom,
        };
        // A label that is wider than its button goes on two lines or shrinks
        // (down to a minimum) before the end of the text is cut.
        draw_label(
            dc,
            &cell.view.label,
            inset,
            px(LABEL_PT),
            px(LABEL_MIN_PT),
            center,
        );
    }
    let _ = null_brush;

    if !state.view.status.is_empty() {
        SetTextColor(
            dc,
            if state.view.status_is_error {
                colour(255, 140, 140)
            } else {
                colour(190, 194, 200)
            },
        );
        // DT_WORDBREAK | DT_END_ELLIPSIS
        text_out(dc, &state.view.status, state.layout.status, 0x10 | 0x8000);
    }

    let _ = BitBlt(screen, 0, 0, w, h, Some(dc), 0, 0, SRCCOPY);
    SelectObject(dc, old_font);
    let _ = DeleteObject(font.into());
    SelectObject(dc, old_bitmap);
    let _ = DeleteObject(HGDIOBJ::from(bitmap));
    let _ = DeleteDC(dc);
    let _ = EndPaint(hwnd, &ps);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panel_layout::{ItemView, Row};
    use crate::projection::ProjectionMode;

    #[test]
    fn every_display_mode_label_fits_its_button_without_being_cut() {
        let view = PanelView {
            rows: vec![Row::Buttons(
                ProjectionMode::ALL
                    .iter()
                    .map(|m| ItemView {
                        item: PanelItem::Projection(*m),
                        label: m.label().to_owned(),
                        state: ItemState::Normal,
                    })
                    .collect(),
            )],
            status: String::new(),
            status_is_error: false,
        };
        // SAFETY: a private memory DC, deleted at the end.
        let dc = unsafe { CreateCompatibleDC(None) };
        for dpi in [96u32, 110, 120, 144, 168, 192] {
            let px = |v: i32| logical_to_physical(v as f32, dpi);
            let l = layout(&view, dpi);
            for cell in &l.cells {
                let avail = cell.rect.width() - 2 * px(4);
                let label = cell.view.label.as_str();
                // SAFETY: measuring on the private DC.
                let w = |t: &str, s: i32| unsafe { label_width(dc, t, s) };
                let fit = fit_label(label, px(LABEL_PT), px(LABEL_MIN_PT), avail, w);
                let widest = match &fit {
                    LabelFit::Line(s) => w(label, *s),
                    LabelFit::TwoLines(a, b, s) => {
                        // two lines must fit the button height
                        let line_h = (*s as f32 * 1.3).round() as i32;
                        assert!(2 * line_h <= cell.rect.height(), "dpi {dpi} {label:?}");
                        w(a, *s).max(w(b, *s))
                    }
                };
                assert!(
                    widest <= avail,
                    "dpi {dpi} {label:?}: {fit:?} {widest} > {avail}"
                );
            }
        }
        // SAFETY: created above.
        unsafe {
            let _ = DeleteDC(dc);
        }
    }
}
