//! Native layered overlay window (Windows only).
//!
//! The window is borderless, topmost, never activated, absent from the
//! taskbar, and covers one display in physical pixels. While idle it lets all
//! clicks through. While a drag is active (`set_interactive(true)`) only the
//! configured tile rectangles accept hits; everything else still passes through.
//!
//! The window belongs to the thread that creates it. That thread must pump
//! messages (see [`pump_messages`]) and drop the overlay.

use crate::geometry::{hit_tile, PxRect};
use crate::{PlatformError, Result};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::CreateSolidBrush;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetWindowLongPtrW,
    PeekMessageW, RegisterClassExW, SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, TranslateMessage, GWLP_USERDATA, GWL_EXSTYLE, HTCLIENT, HTTRANSPARENT,
    HWND_TOPMOST, LWA_ALPHA, MSG, PM_REMOVE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_HIDE,
    SW_SHOWNOACTIVATE, WM_NCDESTROY, WM_NCHITTEST, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

/// State read by the window procedure.
struct State {
    interactive: AtomicBool,
    tiles: Mutex<Vec<PxRect>>,
}

/// One overlay window covering one display.
pub struct OverlayWindow {
    hwnd: HWND,
    state: *mut State,
}

fn os_err(what: &str, e: impl std::fmt::Display) -> PlatformError {
    PlatformError::Os(format!("{what} failed: {e}"))
}

unsafe extern "system" fn wndproc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => {
            let state = GetWindowLongPtrW(h, GWLP_USERDATA) as *const State;
            if state.is_null() || !(*state).interactive.load(Ordering::Relaxed) {
                return LRESULT(HTTRANSPARENT as isize);
            }
            let x = (lp.0 & 0xffff) as i16 as i32;
            let y = ((lp.0 >> 16) & 0xffff) as i16 as i32;
            let hit = (*state)
                .tiles
                .lock()
                .map(|t| hit_tile(&t, x, y).is_some())
                .unwrap_or(false);
            LRESULT(if hit {
                HTCLIENT as isize
            } else {
                HTTRANSPARENT as isize
            })
        }
        WM_NCDESTROY => {
            SetWindowLongPtrW(h, GWLP_USERDATA, 0);
            DefWindowProcW(h, msg, wp, lp)
        }
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}

impl OverlayWindow {
    /// Creates a hidden, click-through overlay over `area` (physical pixels).
    /// `alpha` is the overall opacity, 0 to 255, and `color` is 0x00BBGGRR.
    pub fn new(area: PxRect, color: u32, alpha: u8) -> Result<Self> {
        let state = Box::into_raw(Box::new(State {
            interactive: AtomicBool::new(false),
            tiles: Mutex::new(Vec::new()),
        }));
        // SAFETY: plain Win32 window creation; on failure the state is freed.
        unsafe {
            let hi = GetModuleHandleW(None).map_err(|e| os_err("GetModuleHandle", e))?;
            let class = w!("DisplayWiseOverlay");
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(wndproc),
                hInstance: hi.into(),
                lpszClassName: class,
                hbrBackground: CreateSolidBrush(COLORREF(color)),
                ..Default::default()
            };
            // A second registration of the same class fails harmlessly.
            RegisterClassExW(&wc);
            let created = CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_TOPMOST
                    | WS_EX_NOACTIVATE
                    | WS_EX_TOOLWINDOW,
                class,
                w!("DisplayWise overlay"),
                WS_POPUP,
                area.left,
                area.top,
                area.width(),
                area.height(),
                None,
                None,
                Some(hi.into()),
                None,
            );
            let hwnd = match created {
                Ok(h) => h,
                Err(e) => {
                    drop(Box::from_raw(state));
                    return Err(os_err("CreateWindowEx", e));
                }
            };
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, state as isize);
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha, LWA_ALPHA);
            Ok(Self { hwnd, state })
        }
    }

    /// Handle of the window, for diagnostics.
    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    /// Shows the overlay without taking focus and keeps it topmost.
    pub fn show(&self) {
        // SAFETY: our own window.
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }

    /// Hides the overlay.
    pub fn hide(&self) {
        // SAFETY: our own window.
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }

    /// Sets the tiles (screen pixels) that accept hits while interactive.
    pub fn set_tiles(&self, tiles: Vec<PxRect>) {
        // SAFETY: `state` lives as long as `self`.
        if let Ok(mut t) = unsafe { &*self.state }.tiles.lock() {
            *t = tiles;
        }
    }

    /// Switches between click-through (false) and tiles accepting hits (true).
    pub fn set_interactive(&self, on: bool) {
        // SAFETY: `state` lives as long as `self`; style update on our own window.
        unsafe {
            (*self.state).interactive.store(on, Ordering::Relaxed);
            let mut ex = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            if on {
                ex &= !(WS_EX_TRANSPARENT.0 as isize);
            } else {
                ex |= WS_EX_TRANSPARENT.0 as isize;
            }
            SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, ex);
        }
    }
}

impl Drop for OverlayWindow {
    fn drop(&mut self) {
        // SAFETY: destroys our window on its thread, then frees the state the
        // window procedure can no longer reach.
        unsafe {
            let _ = DestroyWindow(self.hwnd);
            drop(Box::from_raw(self.state));
        }
    }
}

/// Dispatches pending window messages for windows of the calling thread.
pub fn pump_messages() {
    // SAFETY: standard message pump.
    unsafe {
        let mut m = MSG::default();
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::{SendMessageW, WM_NCHITTEST};

    fn hit(o: &OverlayWindow, x: i32, y: i32) -> isize {
        let lp = ((y as u16 as isize) << 16) | (x as u16 as isize);
        // SAFETY: WM_NCHITTEST carries no pointers; the window is ours.
        unsafe { SendMessageW(o.hwnd(), WM_NCHITTEST, Some(WPARAM(0)), Some(LPARAM(lp))).0 }
    }

    #[test]
    fn idle_is_click_through_and_tiles_hit_when_interactive() {
        let area = PxRect::from_size(0, 0, 400, 300);
        let o = OverlayWindow::new(area, 0x00c8_6414, 90).expect("create");
        o.set_tiles(area.grid(2, 1).into_iter().take(1).collect());
        assert_eq!(hit(&o, 50, 50), HTTRANSPARENT as isize);
        o.set_interactive(true);
        assert_eq!(hit(&o, 50, 50), HTCLIENT as isize);
        assert_eq!(hit(&o, 350, 50), HTTRANSPARENT as isize);
        o.set_interactive(false);
        assert_eq!(hit(&o, 50, 50), HTTRANSPARENT as isize);
    }
}
