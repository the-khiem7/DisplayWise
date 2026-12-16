//! Windows drag detection, cursor reads and window placement.

use crate::drag::{
    route_event, DragEvent, DragWatch, WindowFacts, WindowId, EVENT_MOVESIZE_END,
    EVENT_MOVESIZE_START,
};
use crate::geometry::PxRect;
use crate::targets::outer_for_visible;
use crate::{PlatformError, Result};
use std::ffi::c_void;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Mutex;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetClassNameW, GetCursorPos, GetMessageW, GetWindowLongPtrW, GetWindowRect,
    IsWindow, IsWindowVisible, IsZoomed, PeekMessageW, PostThreadMessageW, SetWindowPos,
    ShowWindow, TranslateMessage, GWL_EXSTYLE, GWL_STYLE, MSG, PM_NOREMOVE, SWP_NOACTIVATE,
    SWP_NOZORDER, SW_RESTORE, WINEVENT_OUTOFCONTEXT, WM_QUIT, WM_USER, WS_CHILD, WS_EX_TOOLWINDOW,
};

static SENDER: Mutex<Option<Sender<DragEvent>>> = Mutex::new(None);
static ACTIVE: Mutex<Option<WindowId>> = Mutex::new(None);

fn hwnd(id: WindowId) -> HWND {
    HWND(id as *mut c_void)
}

fn rect_of(r: RECT) -> PxRect {
    PxRect {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    }
}

/// Collects the facts [`crate::drag::is_trackable`] needs.
pub fn window_facts(id: WindowId) -> WindowFacts {
    let h = hwnd(id);
    // SAFETY: read-only queries on a handle; invalid handles make the calls fail.
    unsafe {
        let mut cloaked = 0u32;
        let cloak_ok = DwmGetWindowAttribute(
            h,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut c_void,
            std::mem::size_of::<u32>() as u32,
        )
        .is_ok();
        let style = GetWindowLongPtrW(h, GWL_STYLE) as u32;
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        let mut name = [0u16; 128];
        let len = GetClassNameW(h, &mut name).max(0) as usize;
        WindowFacts {
            visible: IsWindowVisible(h).as_bool(),
            cloaked: cloak_ok && cloaked != 0,
            tool_window: ex & WS_EX_TOOLWINDOW.0 != 0,
            child: style & WS_CHILD.0 != 0,
            class: String::from_utf16_lossy(&name[..len]),
        }
    }
}

unsafe extern "system" fn hook_proc(
    _hook: HWINEVENTHOOK,
    event: u32,
    window: HWND,
    id_object: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    let id = window.0 as WindowId;
    let trackable = event == EVENT_MOVESIZE_START && crate::drag::is_trackable(&window_facts(id));
    let routed = match ACTIVE.lock() {
        Ok(mut active) => route_event(event, id_object, id, trackable, &mut active),
        Err(_) => None,
    };
    if let Some(ev) = routed {
        if let Ok(sender) = SENDER.lock() {
            if let Some(tx) = sender.as_ref() {
                let _ = tx.send(ev);
            }
        }
    }
}

fn clear_watch_state() {
    if let Ok(mut s) = SENDER.lock() {
        *s = None;
    }
    if let Ok(mut a) = ACTIVE.lock() {
        *a = None;
    }
}

/// Starts watching window move/size loops. Only one watcher can run at a time.
pub fn watch_drags() -> Result<(DragWatch, Receiver<DragEvent>)> {
    let (tx, rx) = channel();
    {
        let mut sender = SENDER
            .lock()
            .map_err(|_| PlatformError::Os("drag watcher state is poisoned".into()))?;
        if sender.is_some() {
            return Err(PlatformError::Os(
                "a drag watcher is already running".into(),
            ));
        }
        *sender = Some(tx);
    }
    let (ready_tx, ready_rx) = channel::<std::result::Result<u32, String>>();
    let join = std::thread::spawn(move || {
        // SAFETY: the hook callback is an `extern "system"` function with the
        // documented signature; the hook and the message loop live on this thread.
        unsafe {
            let hook = SetWinEventHook(
                EVENT_MOVESIZE_START,
                EVENT_MOVESIZE_END,
                None,
                Some(hook_proc),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            );
            if hook.0.is_null() {
                let _ = ready_tx.send(Err("SetWinEventHook failed".into()));
                return;
            }
            let mut msg = MSG::default();
            // Touch the queue so posted messages reach this thread.
            let _ = PeekMessageW(&mut msg, None, WM_USER, WM_USER, PM_NOREMOVE);
            let _ = ready_tx.send(Ok(GetCurrentThreadId()));
            while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            let _ = UnhookWinEvent(hook);
        }
    });
    match ready_rx.recv() {
        Ok(Ok(thread_id)) => Ok((
            DragWatch::new(move || {
                // SAFETY: posts WM_QUIT to the watcher thread, which then unhooks.
                unsafe {
                    let _ = PostThreadMessageW(thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
                }
                let _ = join.join();
                clear_watch_state();
            }),
            rx,
        )),
        Ok(Err(msg)) => {
            let _ = join.join();
            clear_watch_state();
            Err(PlatformError::Os(msg))
        }
        Err(_) => {
            clear_watch_state();
            Err(PlatformError::Os("drag watcher thread ended early".into()))
        }
    }
}

/// Cursor position in physical pixels of the virtual desktop.
pub fn cursor_position() -> Result<(i32, i32)> {
    let mut p = POINT::default();
    // SAFETY: `p` is a valid out pointer; this reads the cursor and sends no input.
    unsafe { GetCursorPos(&mut p) }
        .map_err(|e| PlatformError::Os(format!("GetCursorPos failed: {e}")))?;
    Ok((p.x, p.y))
}

/// Window rectangle (including the invisible border).
pub fn window_rect(id: WindowId) -> Result<PxRect> {
    let mut r = RECT::default();
    // SAFETY: `r` is a valid out pointer.
    unsafe { GetWindowRect(hwnd(id), &mut r) }
        .map_err(|e| PlatformError::Os(format!("GetWindowRect failed: {e}")))?;
    Ok(rect_of(r))
}

/// Tells whether a window is maximized.
pub fn is_maximized(id: WindowId) -> Result<bool> {
    let h = hwnd(id);
    // SAFETY: read-only queries on a handle.
    unsafe {
        if !IsWindow(Some(h)).as_bool() {
            return Err(PlatformError::Os("the window no longer exists".into()));
        }
        Ok(IsZoomed(h).as_bool())
    }
}

/// Visible frame bounds (without the invisible border), when the system reports them.
pub fn visible_frame(id: WindowId) -> Option<PxRect> {
    let mut r = RECT::default();
    // SAFETY: `r` is a valid buffer of the size passed.
    unsafe {
        DwmGetWindowAttribute(
            hwnd(id),
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut r as *mut RECT as *mut c_void,
            std::mem::size_of::<RECT>() as u32,
        )
    }
    .ok()
    .map(|()| rect_of(r))
}

/// Places a window so its visible frame equals `target` (physical pixels).
///
/// A maximized window is restored first. The placement runs twice: moving a
/// window to a display with another scale makes the system resize it, and the
/// second pass corrects the size and the invisible border for the new scale.
pub fn place_window(id: WindowId, target: PxRect) -> Result<()> {
    let h = hwnd(id);
    // SAFETY: queries and moves a window by handle; failures are reported.
    unsafe {
        if !IsWindow(Some(h)).as_bool() {
            return Err(PlatformError::Os("the window no longer exists".into()));
        }
        if IsZoomed(h).as_bool() {
            let _ = ShowWindow(h, SW_RESTORE);
        }
    }
    for _ in 0..2 {
        let outer = window_rect(id)?;
        let visible = visible_frame(id).unwrap_or(outer);
        let want = outer_for_visible(target, outer, visible);
        // SAFETY: moves the window; no activation, z-order unchanged.
        unsafe {
            SetWindowPos(
                h,
                None,
                want.left,
                want.top,
                want.width(),
                want.height(),
                SWP_NOZORDER | SWP_NOACTIVATE,
            )
        }
        .map_err(|e| PlatformError::Os(format!("SetWindowPos failed: {e}")))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drag::{is_trackable, OVERLAY_CLASS};
    use windows::core::w;
    use windows::Win32::Foundation::{LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassExW, SW_MAXIMIZE,
        SW_SHOWNOACTIVATE, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_OVERLAPPEDWINDOW,
    };

    unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        DefWindowProcW(h, m, w, l)
    }

    /// An own, visible top-level test window; destroyed on drop.
    struct TestWindow(HWND);

    impl TestWindow {
        fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
            // SAFETY: creates and shows a window owned by this test.
            unsafe {
                let hi = GetModuleHandleW(None).unwrap();
                let class = w!("DisplayWiseTestWindow");
                let wc = WNDCLASSEXW {
                    cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                    lpfnWndProc: Some(proc),
                    hInstance: hi.into(),
                    lpszClassName: class,
                    ..Default::default()
                };
                RegisterClassExW(&wc);
                let hwnd = CreateWindowExW(
                    WS_EX_NOACTIVATE,
                    class,
                    w!("DisplayWise test window"),
                    WS_OVERLAPPEDWINDOW,
                    x,
                    y,
                    w,
                    h,
                    None,
                    None,
                    Some(hi.into()),
                    None,
                )
                .unwrap();
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                Self(hwnd)
            }
        }

        fn id(&self) -> WindowId {
            self.0 .0 as WindowId
        }
    }

    impl Drop for TestWindow {
        fn drop(&mut self) {
            // SAFETY: destroys the window created in `new`.
            unsafe {
                let _ = DestroyWindow(self.0);
            }
        }
    }

    #[test]
    fn own_window_facts_are_trackable() {
        let w = TestWindow::new(200, 200, 400, 300);
        let facts = window_facts(w.id());
        assert!(facts.visible && !facts.child && !facts.tool_window);
        assert_eq!(facts.class, "DisplayWiseTestWindow");
        assert!(is_trackable(&facts));
    }

    #[test]
    fn invalid_handle_is_not_trackable() {
        assert!(!is_trackable(&window_facts(0x7fff_ff01)));
    }

    #[test]
    fn overlay_window_is_not_trackable() {
        use crate::overlay::OverlayWindow;
        let area = PxRect::from_size(100, 100, 200, 150);
        let o = OverlayWindow::new(area, 0x00c8_6414, 90).unwrap();
        o.show();
        let facts = window_facts(o.hwnd().0 as WindowId);
        assert_eq!(facts.class, OVERLAY_CLASS);
        assert!(!is_trackable(&facts));
    }

    #[test]
    fn placement_makes_the_visible_frame_equal_the_target() {
        let w = TestWindow::new(150, 150, 500, 400);
        let target = PxRect::from_size(300, 220, 640, 360);
        place_window(w.id(), target).unwrap();
        let visible = visible_frame(w.id()).unwrap_or_else(|| window_rect(w.id()).unwrap());
        assert_eq!(visible, target);
    }

    #[test]
    fn placement_restores_a_maximized_window_first() {
        let w = TestWindow::new(150, 150, 500, 400);
        // SAFETY: maximizes our own window.
        unsafe {
            let _ = ShowWindow(w.0, SW_MAXIMIZE);
            assert!(IsZoomed(w.0).as_bool());
        }
        let target = PxRect::from_size(260, 180, 480, 320);
        place_window(w.id(), target).unwrap();
        // SAFETY: reads our own window.
        assert!(!unsafe { IsZoomed(w.0) }.as_bool());
        let visible = visible_frame(w.id()).unwrap_or_else(|| window_rect(w.id()).unwrap());
        assert_eq!(visible, target);
    }

    #[test]
    fn placing_a_destroyed_window_fails() {
        let id = {
            let w = TestWindow::new(150, 150, 300, 200);
            w.id()
        };
        assert!(place_window(id, PxRect::from_size(0, 0, 100, 100)).is_err());
    }

    #[test]
    fn cursor_position_is_readable() {
        assert!(cursor_position().is_ok());
    }

    #[test]
    fn watcher_starts_stops_and_rejects_a_second_one() {
        // Only this test uses the watcher state.
        let (watch, rx) = watch_drags().expect("hook installs");
        assert!(watch_drags().is_err(), "second watcher is refused");
        assert!(rx.try_recv().is_err(), "no events without a drag");
        drop(watch);
        let (again, _rx) = watch_drags().expect("can restart after stop");
        drop(again);
    }
}
