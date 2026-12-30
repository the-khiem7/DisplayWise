//! The quick panel window (Windows).
//!
//! A layered popup window on its own thread shows a [`PanelView`] drawn by
//! [`crate::panel_draw`] with per-pixel alpha (`UpdateLayeredWindow`), so the
//! rounded body and its `elevation.3` shadow blend with the desktop, as the
//! drag panel does. The window reports presses: the mouse and the touch
//! (pointer) messages call the same two functions, `press` and `release`,
//! which use [`panel_layout::hit`]; the keyboard goes through
//! [`crate::panel_focus`]; screen readers get the tree of
//! [`crate::panel_a11y`] through the AccessKit Windows adapter and press
//! through the same click event. The same thread registers the global hotkey,
//! because a hotkey belongs to the thread that registered it.
//!
//! [`panel_layout::hit`]: crate::panel_layout::hit

use crate::geometry::{logical_to_physical, PxRect};
use crate::hotkey::Hotkey;
use crate::icons;
use crate::overlay::{text_line, update_layered};
use crate::panel_a11y;
use crate::panel_draw::{render, Look};
use crate::panel_focus::{Focus, Key, KeyAction};
use crate::panel_layout::{
    hit, layout, surface_margin, surface_rect, ItemState, Layout, PanelItem, PanelView,
};
use crate::panel_motion::{spin, Channel, Enter, Fades};
use crate::raster::Mask;
use crate::theme::{Preferences, Theme};
use crate::windows_theme::WindowsValues;
use crate::{PlatformError, Result};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Instant;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, RegisterHotKey, ReleaseCapture, SetCapture, SetFocus,
    TrackMouseEvent, UnregisterHotKey, HOT_KEY_MODIFIERS, TME_LEAVE, TRACKMOUSEEVENT, VK_DOWN,
    VK_END, VK_ESCAPE, VK_HOME, VK_LBUTTON, VK_LEFT, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE,
    VK_TAB, VK_UP,
};
use windows::Win32::UI::Input::Pointer::{GetPointerInfo, GetPointerType, POINTER_INFO};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos,
    GetForegroundWindow, GetMessageW, GetWindowLongPtrW, KillTimer, LoadCursorW, PostMessageW,
    PostThreadMessageW, RegisterClassW, SetForegroundWindow, SetTimer, SetWindowLongPtrW,
    ShowWindow, TranslateMessage, CREATESTRUCTW, GWLP_USERDATA, IDC_ARROW, MSG, SW_HIDE, SW_SHOW,
    WM_ACTIVATE, WM_APP, WM_CLOSE, WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND, WM_GETOBJECT,
    WM_HOTKEY, WM_KEYDOWN, WM_KILLFOCUS, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCCREATE,
    WM_PAINT, WM_POINTERDOWN, WM_POINTERUP, WM_SETFOCUS, WM_TIMER, WNDCLASSW, WS_EX_LAYERED,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

/// Why the panel window went away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseReason {
    /// The Esc key was pressed on the panel.
    Escape,
    /// Another window became the foreground window.
    FocusLost,
    /// A mouse button was pressed outside the panel body.
    ClickOutside,
    /// The window was asked to close.
    Requested,
}

/// What the panel thread reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PanelEvent {
    /// A control was pressed and released, activated with Enter or Space,
    /// or invoked by assistive technology.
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
    Show(PanelView, PxRect, u32, Preferences),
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

/// Window class of the panel window.
pub const CLASS_NAME_TEXT: &str = "DisplayWiseQuickPanel";
const CLASS_NAME: PCWSTR = w!("DisplayWiseQuickPanel");
const HOTKEY_ID: i32 = 1;
const OUTSIDE_TIMER: usize = 1;
const ANIM_TIMER: usize = 2;
/// About one frame at 60 Hz.
const FRAME_MS: u32 = 16;
const MOD_NOREPEAT: u32 = 0x4000;
/// `WM_MOUSELEAVE`, sent after `TrackMouseEvent` with `TME_LEAVE`.
const WM_MOUSELEAVE: u32 = 0x02A3;
/// Posted by the accessibility action handler, which may run on another
/// thread.
const WM_A11Y_ACTION: u32 = WM_APP + 1;
/// Text masks kept for redraws before the cache is emptied.
const TEXT_CACHE_MAX: usize = 512;

struct State {
    events: Sender<PanelEvent>,
    hwnd: HWND,
    view: PanelView,
    layout: Layout,
    dpi: u32,
    /// The panel body in screen pixels (the window adds the shadow margin).
    body: PxRect,
    theme: Theme,
    hover: Option<PanelItem>,
    pressed: Option<PanelItem>,
    focus: Focus,
    fades: Fades,
    enter: Enter,
    clock: Instant,
    animating: bool,
    tracking_leave: bool,
    concealed: bool,
    hotkey_registered: bool,
    a11y: Option<accesskit_windows::Adapter>,
    a11y_tx: Sender<accesskit::ActionRequest>,
    a11y_rx: Receiver<accesskit::ActionRequest>,
    texts: RefCell<HashMap<(String, i32, u16), Mask>>,
    icons: RefCell<HashMap<(&'static str, u32), Option<Mask>>>,
}

impl State {
    fn now(&self) -> u64 {
        self.clock.elapsed().as_millis() as u64
    }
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

    /// Opens the panel with its body at `rect` (physical pixels) for a
    /// display of `dpi` and makes it the foreground window. The window is
    /// larger by the shadow margin on every side. `prefs` are the appearance
    /// settings; the system values (app mode for `System`, accent, high
    /// contrast, animations) are read when the panel opens.
    pub fn show(&self, view: PanelView, rect: PxRect, dpi: u32, prefs: Preferences) {
        self.send(Cmd::Show(view, rect, dpi, prefs));
    }

    /// Replaces the content and moves the body to `rect`, without focus.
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

/// The panel key for a virtual key code, with Shift held or not.
pub fn key_of(vk: u16, shift: bool) -> Option<Key> {
    Some(match vk {
        v if v == VK_TAB.0 && shift => Key::BackTab,
        v if v == VK_TAB.0 => Key::Tab,
        v if v == VK_LEFT.0 => Key::Left,
        v if v == VK_RIGHT.0 => Key::Right,
        v if v == VK_UP.0 => Key::Up,
        v if v == VK_DOWN.0 => Key::Down,
        v if v == VK_HOME.0 => Key::Home,
        v if v == VK_END.0 => Key::End,
        v if v == VK_RETURN.0 => Key::Enter,
        v if v == VK_SPACE.0 => Key::Space,
        v if v == VK_ESCAPE.0 => Key::Escape,
        _ => return None,
    })
}

/// Hands the first full tree to the adapter.
struct Activation(Option<accesskit::TreeUpdate>);

impl accesskit::ActivationHandler for Activation {
    fn request_initial_tree(&mut self) -> Option<accesskit::TreeUpdate> {
        self.0.take()
    }
}

/// Queues requests from assistive technology for the panel thread.
struct Actions {
    tx: Sender<accesskit::ActionRequest>,
    hwnd: isize,
}

impl accesskit::ActionHandler for Actions {
    fn do_action(&mut self, request: accesskit::ActionRequest) {
        if self.tx.send(request).is_ok() {
            // SAFETY: posts a message to the panel window; it may be gone.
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

        let (a11y_tx, a11y_rx) = channel();
        let mut state = Box::new(State {
            events,
            hwnd: HWND::default(),
            view: PanelView::default(),
            layout: layout(&PanelView::default(), 96),
            dpi: 96,
            body: PxRect::from_size(0, 0, 0, 0),
            theme: Theme::LIGHT,
            hover: None,
            pressed: None,
            focus: Focus::default(),
            fades: Fades::new(false),
            enter: Enter {
                start: 0,
                reduced: true,
            },
            clock: Instant::now(),
            animating: false,
            tracking_leave: false,
            concealed: false,
            hotkey_registered: false,
            a11y: None,
            a11y_tx,
            a11y_rx,
            texts: RefCell::default(),
            icons: RefCell::default(),
        });
        let state_ptr: *mut State = &mut *state;
        let mut msg = MSG::default();
        'run: while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            match msg.message {
                WM_APP if msg.hwnd.is_invalid() => {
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
        Cmd::Show(view, rect, dpi, prefs) => {
            destroy(state, shared);
            let s = &mut *state;
            // read-only: app mode, accent, high contrast and animations
            s.theme = Theme::resolve(prefs, &WindowsValues);
            s.layout = layout(&view, dpi);
            s.view = view;
            s.dpi = dpi;
            s.body = rect;
            s.hover = None;
            s.pressed = None;
            s.focus = Focus::default();
            s.fades = Fades::new(s.theme.reduced_motion);
            s.enter = Enter {
                start: s.now(),
                reduced: s.theme.reduced_motion,
            };
            s.concealed = false;
            s.tracking_leave = false;
            if s.texts.borrow().len() > TEXT_CACHE_MAX {
                s.texts.borrow_mut().clear();
            }
            let surface = surface_rect(rect, dpi);
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                CLASS_NAME,
                w!("DisplayWise quick panel"),
                WS_POPUP,
                surface.left,
                surface.top,
                surface.width(),
                surface.height(),
                None,
                None,
                Some(windows::Win32::Foundation::HINSTANCE(hinstance as *mut _)),
                Some(state as *const std::ffi::c_void),
            );
            if let Ok(hwnd) = hwnd {
                s.hwnd = hwnd;
                shared.hwnd.store(hwnd.0 as isize, Ordering::SeqCst);
                // created before any WM_GETOBJECT, as the adapter asks
                s.a11y = Some(accesskit_windows::Adapter::new(
                    accesskit_windows::HWND(hwnd.0),
                    false,
                    Actions {
                        tx: s.a11y_tx.clone(),
                        hwnd: hwnd.0 as isize,
                    },
                ));
                // the image goes up first: a layered window shows nothing
                // until it has one
                present(s);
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
            s.body = rect;
            s.focus.sync(&s.layout);
            if s.hover.is_some() && s.layout.cell(s.hover.unwrap()).is_none() {
                s.hover = None;
            }
            if !s.hwnd.is_invalid() {
                present(s);
                a11y_update(s);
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

/// Draws the panel and puts it on the layered window; keeps the frame timer
/// running while something moves.
fn present(s: &mut State) {
    if s.hwnd.is_invalid() {
        return;
    }
    let now = s.now();
    let busy = s.layout.cells.iter().any(|c| c.state == ItemState::Busy)
        || s.view.status_kind == crate::panel_layout::StatusKind::Busy;
    let look = Look {
        hover: s.fades.snapshot(Channel::Hover, now),
        press: s.fades.snapshot(Channel::Press, now),
        focus: s.focus.ring(),
        spin: spin(now, s.theme.reduced_motion),
    };
    let texts = &s.texts;
    let text = |t: &str, px: i32, weight: u16| -> Mask {
        texts
            .borrow_mut()
            .entry((t.to_owned(), px, weight))
            .or_insert_with(|| text_line(t, px, weight))
            .clone()
    };
    let icon_cache = &s.icons;
    let icon = |name: &str, px: u32| -> Option<Mask> {
        let key = icons::ICONS
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(n, _)| *n)?;
        icon_cache
            .borrow_mut()
            .entry((key, px))
            .or_insert_with(|| icons::rasterize(key, px))
            .clone()
    };
    let canvas = render(&s.layout, &s.view, &look, &s.theme, &text, &icon);
    let (alpha, offset) = s.enter.at(now);
    let dy = logical_to_physical(offset, s.dpi);
    let mut surface = surface_rect(s.body, s.dpi);
    surface.top += dy;
    surface.bottom += dy;
    if let Err(e) = update_layered(s.hwnd, surface, &canvas, (alpha * 255.0).round() as u8) {
        eprintln!("quick panel: {e}");
    }
    s.fades.prune(now);
    let moving =
        s.fades.animating(now) || s.enter.animating(now) || (busy && !s.theme.reduced_motion);
    if moving != s.animating {
        s.animating = moving;
        // SAFETY: timers of our own window.
        unsafe {
            if moving {
                SetTimer(Some(s.hwnd), ANIM_TIMER, FRAME_MS, None);
            } else {
                let _ = KillTimer(Some(s.hwnd), ANIM_TIMER);
            }
        }
    }
}

/// Sends the current tree to the accessibility adapter when a client uses it.
fn a11y_update(s: &mut State) {
    let Some(mut adapter) = s.a11y.take() else {
        return;
    };
    let m = surface_margin(s.dpi);
    let tree = panel_a11y::tree(&s.layout, &s.view, s.focus.item, (m, m));
    let events = adapter.update_if_active(|| tree);
    s.a11y = Some(adapter);
    if let Some(events) = events {
        events.raise();
    }
}

/// Destroys the window when one exists.
///
/// # Safety
/// `state` points at the state owned by the panel thread.
unsafe fn destroy(state: *mut State, shared: &Shared) {
    // forget the handle first: destroying an active window sends a
    // deactivation, which must not be reported as a close by the user
    let hwnd = std::mem::take(&mut (*state).hwnd);
    (*state).a11y = None;
    (*state).animating = false;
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

/// A client position as a body position.
fn to_body(state: &State, x: i32, y: i32) -> (i32, i32) {
    let m = surface_margin(state.dpi);
    (x - m, y - m)
}

fn set_hover(state: &mut State, over: Option<PanelItem>) {
    if over == state.hover {
        return;
    }
    let now = state.now();
    if let Some(old) = state.hover {
        state.fades.set(old, Channel::Hover, false, now);
    }
    if let Some(new) = over {
        state.fades.set(new, Channel::Hover, true, now);
    }
    state.hover = over;
    present(state);
}

/// A press at a client position: mouse and touch both come here. A press
/// on the shadow, outside the body, closes the panel as a click outside.
unsafe fn press(state: &mut State, x: i32, y: i32) -> bool {
    let (bx, by) = to_body(state, x, y);
    if !state.layout.body().contains(bx, by) {
        close(state, CloseReason::ClickOutside);
        return false;
    }
    let now = state.now();
    state.pressed = hit(&state.layout, bx, by);
    state.focus.pointer(state.pressed);
    if let Some(item) = state.pressed {
        state.fades.set(item, Channel::Press, true, now);
    }
    set_hover(state, state.pressed);
    present(state);
    true
}

/// A release at a client position: a click when it lands on the pressed control.
fn release(state: &mut State, x: i32, y: i32) {
    let (bx, by) = to_body(state, x, y);
    let pressed = state.pressed.take();
    let released = hit(&state.layout, bx, by);
    if let Some(item) = pressed {
        let now = state.now();
        state.fades.set(item, Channel::Press, false, now);
    }
    present(state);
    if let (Some(a), Some(b)) = (pressed, released) {
        if a == b {
            let _ = state.events.send(PanelEvent::Click(a));
        }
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
    state.a11y = None;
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

/// Runs a key through the focus model.
unsafe fn key(state: &mut State, key: Key) {
    match state.focus.key(&state.layout, state.view.mode, key) {
        KeyAction::None => {}
        KeyAction::Moved => {
            present(state);
            a11y_update(state);
        }
        KeyAction::Activate(item) => {
            let _ = state.events.send(PanelEvent::Click(item));
        }
        KeyAction::Close => close(state, CloseReason::Escape),
    }
}

/// Handles the requests queued by assistive technology.
fn a11y_actions(state: &mut State) {
    while let Ok(request) = state.a11y_rx.try_recv() {
        let Some(item) = panel_a11y::item_for(&state.layout, request.target_node) else {
            continue;
        };
        let pressable = state.layout.cell(item).is_some_and(|c| c.state.pressable());
        match request.action {
            accesskit::Action::Click if pressable => {
                let _ = state.events.send(PanelEvent::Click(item));
            }
            accesskit::Action::Focus if pressable => {
                state.focus.item = Some(item);
                state.focus.visible = true;
                present(state);
                a11y_update(state);
            }
            _ => {}
        }
    }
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
        WM_PAINT => DefWindowProcW(hwnd, message, wparam, lparam),
        WM_DPICHANGED => LRESULT(0),
        WM_GETOBJECT => {
            // the adapter is taken out while it answers, so a nested
            // WM_GETOBJECT goes to the default handling
            let Some(mut adapter) = state.a11y.take() else {
                return DefWindowProcW(hwnd, message, wparam, lparam);
            };
            let m = surface_margin(state.dpi);
            let mut activation = Activation(Some(panel_a11y::tree(
                &state.layout,
                &state.view,
                state.focus.item,
                (m, m),
            )));
            let result = adapter.handle_wm_getobject(
                accesskit_windows::WPARAM(wparam.0),
                accesskit_windows::LPARAM(lparam.0),
                &mut activation,
            );
            state.a11y = Some(adapter);
            match result {
                Some(r) => {
                    let r: accesskit_windows::LRESULT = r.into();
                    LRESULT(r.0)
                }
                None => DefWindowProcW(hwnd, message, wparam, lparam),
            }
        }
        WM_A11Y_ACTION => {
            a11y_actions(state);
            LRESULT(0)
        }
        WM_SETFOCUS | WM_KILLFOCUS => {
            if let Some(mut adapter) = state.a11y.take() {
                let events = adapter.update_window_focus_state(message == WM_SETFOCUS);
                state.a11y = Some(adapter);
                if let Some(events) = events {
                    events.raise();
                }
            }
            DefWindowProcW(hwnd, message, wparam, lparam)
        }
        WM_LBUTTONDOWN => {
            if press(state, x_of(lparam), y_of(lparam)) {
                let _ = SetCapture(hwnd);
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let _ = ReleaseCapture();
            release(state, x_of(lparam), y_of(lparam));
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            if !state.tracking_leave {
                let mut track = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                state.tracking_leave = TrackMouseEvent(&mut track).is_ok();
            }
            let (bx, by) = to_body(state, x_of(lparam), y_of(lparam));
            let over = hit(&state.layout, bx, by);
            set_hover(state, over);
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            state.tracking_leave = false;
            set_hover(state, None);
            LRESULT(0)
        }
        WM_POINTERDOWN | WM_POINTERUP => match pointer_client_position(hwnd, wparam) {
            Some((x, y, true)) => {
                if message == WM_POINTERDOWN {
                    press(state, x, y);
                } else {
                    release(state, x, y);
                    set_hover(state, None);
                }
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, message, wparam, lparam),
        },
        WM_KEYDOWN => {
            let shift = GetKeyState(i32::from(VK_SHIFT.0)) < 0;
            match key_of(wparam.0 as u16, shift) {
                Some(k) => {
                    key(state, k);
                    LRESULT(0)
                }
                None => DefWindowProcW(hwnd, message, wparam, lparam),
            }
        }
        WM_ACTIVATE => {
            if (wparam.0 & 0xffff) == 0 && !state.concealed {
                close(state, CloseReason::FocusLost);
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, message, wparam, lparam)
        }
        WM_TIMER if wparam.0 == ANIM_TIMER => {
            present(state);
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == OUTSIDE_TIMER => {
            // a click outside while the panel is not the foreground window
            if !state.concealed && GetForegroundWindow() != hwnd {
                let down = GetAsyncKeyState(i32::from(VK_LBUTTON.0)) as u16 & 0x8000 != 0;
                let mut at = POINT::default();
                if down && GetCursorPos(&mut at).is_ok() && !state.body.contains(at.x, at.y) {
                    close(state, CloseReason::ClickOutside);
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
            let _ = KillTimer(Some(hwnd), ANIM_TIMER);
            let _ = ReleaseCapture();
            state.hwnd = HWND::default();
            state.a11y = None;
            state.animating = false;
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            DefWindowProcW(hwnd, message, wparam, lparam)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panel_draw::{EMPTY_ACTION, EMPTY_LINE, EMPTY_TITLE, MODE_LABEL, TITLE};
    use crate::panel_layout::{px, CellKind, GroupRow, TileView};
    use crate::projection::ProjectionMode;
    use crate::tokens::{size, space, typography};

    #[test]
    fn keys_map_to_the_focus_model() {
        assert_eq!(key_of(VK_TAB.0, false), Some(Key::Tab));
        assert_eq!(key_of(VK_TAB.0, true), Some(Key::BackTab));
        assert_eq!(key_of(VK_SPACE.0, false), Some(Key::Space));
        assert_eq!(key_of(VK_RETURN.0, true), Some(Key::Enter));
        assert_eq!(key_of(VK_ESCAPE.0, false), Some(Key::Escape));
        assert_eq!(key_of(VK_LEFT.0, false), Some(Key::Left));
        assert_eq!(key_of(VK_END.0, false), Some(Key::End));
        assert_eq!(key_of(0x41, false), None, "A");
    }

    fn real_view() -> PanelView {
        let t = |item, label: &str, caption: &str| TileView {
            item,
            label: label.into(),
            caption: caption.into(),
            icon: "mic",
            state: ItemState::Normal,
            toggle: false,
        };
        PanelView {
            tiles: vec![
                t(PanelItem::ShowDesktop, "Desktop", ""),
                t(PanelItem::Screenshot, "Screenshot", ""),
                t(PanelItem::Record, "Record", "Opened"),
                t(PanelItem::Mic, "Microphone", "No microphone"),
                t(PanelItem::CursorLock, "Cursor lock", "Display 1"),
            ],
            mode: Some(ProjectionMode::Extend),
            single_display: false,
            groups_label: "App groups".into(),
            groups: vec![GroupRow {
                id: 1,
                name: "Code".into(),
                caption: "1 of 3".into(),
                state: ItemState::Busy,
            }],
            status: String::new(),
            status_kind: Default::default(),
        }
    }

    /// Every fixed text of the panel fits its place in the real system font
    /// at every scale, so nothing is cut (measured on a memory DC; no window).
    #[test]
    fn every_fixed_text_fits_in_the_system_font_from_100_to_200_percent() {
        for dpi in [96u32, 110, 120, 144, 168, 192] {
            let p = |v: f32| px(v, dpi);
            let view = real_view();
            let l = layout(&view, dpi);
            let width = |t: &str, style: crate::tokens::TypeStyle, weight: u16| {
                text_line(t, p(style.size), weight).width as i32
            };
            for c in &l.cells {
                match c.kind {
                    CellKind::Segment(i) => {
                        let label = ProjectionMode::ALL[i].label();
                        let w = width(label, typography::CAPTION, 400);
                        let room = c.rect.width() - 2 * p(space::XXS);
                        assert!(w <= room, "dpi {dpi} {label}: {w} > {room}");
                    }
                    CellKind::Tile(i) => {
                        let tile = &view.tiles[i];
                        let inner = c.rect.width() - 2 * (p(space::MD) + p(size::STROKE));
                        let w = width(&tile.label, typography::BODY_STRONG, 600);
                        assert!(w <= inner, "dpi {dpi} {}: {w} > {inner}", tile.label);
                        let cw = width(&tile.caption, typography::CAPTION, 400);
                        let room = inner - p(size::ICON_LG) - p(space::SM);
                        assert!(cw <= room, "dpi {dpi} {}: {cw} > {room}", tile.caption);
                    }
                    CellKind::EmptyAction => unreachable!(),
                    _ => {}
                }
            }
            let empty = layout(
                &PanelView {
                    groups: Vec::new(),
                    ..real_view()
                },
                dpi,
            );
            let b = empty
                .cells
                .iter()
                .find(|c| c.kind == CellKind::EmptyAction)
                .unwrap();
            let w = width(EMPTY_ACTION, typography::BODY, 400);
            assert!(
                w <= b.rect.width() - 2 * p(space::MD),
                "dpi {dpi} button {w}"
            );
            let card = empty.empty.unwrap().width() - 2 * p(space::LG);
            for (t, style, weight) in [
                (EMPTY_TITLE, typography::BODY_STRONG, 600),
                (EMPTY_LINE, typography::CAPTION, 400),
            ] {
                let w = width(t, style, weight);
                assert!(w <= card, "dpi {dpi} {t}: {w} > {card}");
            }
            assert!(width(TITLE, typography::BODY_STRONG, 600) <= l.title.width());
            assert!(width(MODE_LABEL, typography::CAPTION, 600) <= l.mode_label.width());
            // a text line fits its line box height
            let cell = text_line("Ag", p(typography::BODY_STRONG.size), 600).height as i32;
            assert!(
                cell <= p(typography::BODY_STRONG.line) + 1,
                "dpi {dpi}: {cell}"
            );
        }
    }
}

/// The auto-hide taskbars on the edges of the display at `monitor`, with
/// their thickness in pixels (read only, through `SHAppBarMessage`).
pub fn autohide_bars(monitor: PxRect) -> Vec<(crate::panel_layout::Edge, i32)> {
    use crate::panel_layout::Edge;
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::Shell::{
        SHAppBarMessage, ABE_BOTTOM, ABE_LEFT, ABE_RIGHT, ABE_TOP, ABM_GETAUTOHIDEBAREX, APPBARDATA,
    };
    use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;
    let rc = RECT {
        left: monitor.left,
        top: monitor.top,
        right: monitor.right,
        bottom: monitor.bottom,
    };
    let mut out = Vec::new();
    for (edge, abe) in [
        (Edge::Bottom, ABE_BOTTOM),
        (Edge::Top, ABE_TOP),
        (Edge::Left, ABE_LEFT),
        (Edge::Right, ABE_RIGHT),
    ] {
        let mut data = APPBARDATA {
            cbSize: std::mem::size_of::<APPBARDATA>() as u32,
            uEdge: abe,
            rc,
            ..Default::default()
        };
        // SAFETY: `data` is sized and filled as the message asks; the call
        // only reads the shell's state.
        let bar = unsafe { SHAppBarMessage(ABM_GETAUTOHIDEBAREX, &mut data) };
        if bar == 0 {
            continue;
        }
        let mut r = RECT::default();
        // SAFETY: reads the rectangle of the bar window the shell named.
        if unsafe { GetWindowRect(HWND(bar as *mut _), &mut r) }.is_err() {
            continue;
        }
        let thick = match edge {
            Edge::Bottom | Edge::Top => r.bottom - r.top,
            Edge::Left | Edge::Right => r.right - r.left,
        };
        // a hidden bar keeps its size; a value past a quarter of the display
        // is not a taskbar
        let limit = match edge {
            Edge::Bottom | Edge::Top => monitor.height() / 4,
            Edge::Left | Edge::Right => monitor.width() / 4,
        };
        if thick > 0 && thick <= limit {
            out.push((edge, thick));
        }
    }
    out
}
