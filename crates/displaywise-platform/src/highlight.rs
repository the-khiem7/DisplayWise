//! The shake-to-locate highlight (Windows): a ring around the cursor that
//! shrinks and fades in about 600 ms.
//!
//! The ring is a layered window with a colour key, so everything outside the
//! ring is fully transparent. It is top-most, never activated, click-through,
//! absent from the taskbar, kept on one display, and destroyed when the
//! animation ends. Each ring runs on its own short-lived thread.

use crate::geometry::PxRect;
use crate::shake::{ring_frame, ring_window, RING_DURATION_MS};
use crate::{PlatformError, Result};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc::channel;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreatePen, CreateSolidBrush, DeleteDC,
    DeleteObject, Ellipse, FillRect, GetDC, GetStockObject, ReleaseDC, SelectObject, NULL_BRUSH,
    PS_SOLID, SRCCOPY,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, PeekMessageW, RegisterClassW,
    SetLayeredWindowAttributes, ShowWindow, TranslateMessage, LWA_ALPHA, LWA_COLORKEY, MSG,
    PM_REMOVE, SW_SHOWNOACTIVATE, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

/// Class name of the highlight window.
pub const HIGHLIGHT_CLASS: &str = "DisplayWiseHighlight";
/// Colour (0x00BBGGRR) that is fully transparent.
const KEY: u32 = 0x00FF_00FF;
/// Colour (0x00BBGGRR) of the ring.
const RING: u32 = 0x00ED_802F;
const FRAME: Duration = Duration::from_millis(16);

/// A running highlight. Dropping it does not stop the animation.
pub struct Ring {
    hwnd: Arc<AtomicIsize>,
    rect: PxRect,
    thread: Option<JoinHandle<()>>,
}

unsafe extern "system" fn wndproc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    DefWindowProcW(h, msg, wp, lp)
}

impl Ring {
    /// Starts a ring around `center` on `display` and returns at once.
    pub fn start(center: (i32, i32), display: PxRect, dpi: u32) -> Result<Ring> {
        let rect = ring_window(center, display, dpi);
        if rect.width() <= 0 || rect.height() <= 0 {
            return Err(PlatformError::Os("the cursor is not on the display".into()));
        }
        let hwnd = Arc::new(AtomicIsize::new(0));
        let shared = Arc::clone(&hwnd);
        let (ready_tx, ready_rx) = channel();
        let thread = std::thread::Builder::new()
            .name("displaywise-highlight".to_owned())
            .spawn(move || run(center, rect, dpi, shared, ready_tx))
            .map_err(|e| PlatformError::Os(format!("highlight thread not started: {e}")))?;
        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Ring {
                hwnd,
                rect,
                thread: Some(thread),
            }),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(e)
            }
            Err(_) => Err(PlatformError::Os("highlight thread ended at start".into())),
        }
    }

    /// The window handle while the ring is on screen.
    pub fn window(&self) -> Option<isize> {
        match self.hwnd.load(Ordering::SeqCst) {
            0 => None,
            h => Some(h),
        }
    }

    /// The rectangle of the window, in physical pixels.
    pub fn rect(&self) -> PxRect {
        self.rect
    }

    /// Waits until the ring is gone.
    pub fn wait(mut self) {
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run(
    center: (i32, i32),
    rect: PxRect,
    dpi: u32,
    shared: Arc<AtomicIsize>,
    ready: std::sync::mpsc::Sender<Result<()>>,
) {
    // SAFETY: creates, draws and destroys one window on this thread.
    unsafe {
        let hinstance = GetModuleHandleW(None).unwrap_or_default();
        let class = w!("DisplayWiseHighlight");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: hinstance.into(),
            lpszClassName: class,
            ..Default::default()
        };
        // a second registration fails harmlessly
        RegisterClassW(&wc);
        let hwnd = match CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            class,
            w!("DisplayWise highlight"),
            WS_POPUP,
            rect.left,
            rect.top,
            rect.width(),
            rect.height(),
            None,
            None,
            Some(hinstance.into()),
            None,
        ) {
            Ok(h) => h,
            Err(e) => {
                let _ = ready.send(Err(PlatformError::Os(format!(
                    "CreateWindowEx failed: {e}"
                ))));
                return;
            }
        };
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(KEY), 255, LWA_COLORKEY | LWA_ALPHA);
        let start = Instant::now();
        // the first frame is drawn before the window is shown
        draw(hwnd, center, rect, dpi, 0);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        shared.store(hwnd.0 as isize, Ordering::SeqCst);
        let _ = ready.send(Ok(()));
        loop {
            let elapsed = start.elapsed().as_millis() as u64;
            if elapsed >= RING_DURATION_MS {
                break;
            }
            draw(hwnd, center, rect, dpi, elapsed);
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            std::thread::sleep(FRAME);
        }
        shared.store(0, Ordering::SeqCst);
        let _ = DestroyWindow(hwnd);
    }
}

/// Draws the ring of `elapsed` ms into the window.
///
/// # Safety
/// `hwnd` is a window of the calling thread.
unsafe fn draw(hwnd: HWND, center: (i32, i32), rect: PxRect, dpi: u32, elapsed: u64) {
    let Some(frame) = ring_frame(elapsed, dpi) else {
        return;
    };
    let (w, h) = (rect.width(), rect.height());
    let dc = GetDC(Some(hwnd));
    let mem = CreateCompatibleDC(Some(dc));
    let bmp = CreateCompatibleBitmap(dc, w, h);
    let old = SelectObject(mem, bmp.into());
    let key_brush = CreateSolidBrush(COLORREF(KEY));
    FillRect(
        mem,
        &RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        },
        key_brush,
    );
    let pen = CreatePen(PS_SOLID, frame.thickness, COLORREF(RING));
    let old_pen = SelectObject(mem, pen.into());
    let old_brush = SelectObject(mem, GetStockObject(NULL_BRUSH));
    let (cx, cy) = (center.0 - rect.left, center.1 - rect.top);
    let r = frame.radius;
    let _ = Ellipse(mem, cx - r, cy - r, cx + r, cy + r);
    SelectObject(mem, old_brush);
    SelectObject(mem, old_pen);
    let _ = BitBlt(dc, 0, 0, w, h, Some(mem), 0, 0, SRCCOPY);
    let _ = SetLayeredWindowAttributes(hwnd, COLORREF(KEY), frame.alpha, LWA_COLORKEY | LWA_ALPHA);
    let _ = DeleteObject(pen.into());
    let _ = DeleteObject(key_brush.into());
    SelectObject(mem, old);
    let _ = DeleteObject(bmp.into());
    let _ = DeleteDC(mem);
    ReleaseDC(Some(hwnd), dc);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ring_appears_and_then_its_window_is_gone() {
        let display = PxRect::from_size(0, 0, 800, 600);
        let ring = Ring::start((400, 300), display, 96).expect("start");
        let started = Instant::now();
        assert!(ring.window().is_some());
        ring.wait();
        let took = started.elapsed();
        assert!(took >= Duration::from_millis(400) && took < Duration::from_secs(3));
    }

    #[test]
    fn a_cursor_off_the_display_gives_no_ring() {
        let display = PxRect::from_size(0, 0, 800, 600);
        assert!(Ring::start((5000, 5000), display, 96).is_err());
    }
}
