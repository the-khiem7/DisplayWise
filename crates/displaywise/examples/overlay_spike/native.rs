//! Option (b): a native layered window drawn with plain Win32.

use crate::probe::{self, Mon};
use std::fmt::Write as _;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{CreateSolidBrush, UpdateWindow};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetWindowLongPtrW,
    PeekMessageW, RegisterClassExW, SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, TranslateMessage, GWL_EXSTYLE, HTCLIENT, HTTRANSPARENT, HWND_TOPMOST, LWA_ALPHA,
    MSG, PM_REMOVE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_HIDE, SW_SHOWNOACTIVATE,
    WM_NCHITTEST, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};

/// True while a drag is active: tiles accept hits.
static INTERACTIVE: AtomicBool = AtomicBool::new(false);
/// Left edge and width of the tile region in screen pixels (left half).
static TILE_RIGHT: AtomicI32 = AtomicI32::new(0);

unsafe extern "system" fn wndproc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_NCHITTEST {
        if !INTERACTIVE.load(Ordering::Relaxed) {
            return LRESULT(HTTRANSPARENT as isize);
        }
        let x = (lp.0 & 0xffff) as i16 as i32;
        return if x < TILE_RIGHT.load(Ordering::Relaxed) {
            LRESULT(HTCLIENT as isize)
        } else {
            LRESULT(HTTRANSPARENT as isize)
        };
    }
    DefWindowProcW(h, msg, wp, lp)
}

fn set_click_through(h: HWND, on: bool) {
    // SAFETY: style update on our own window.
    unsafe {
        let mut ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
        if on {
            ex |= WS_EX_TRANSPARENT.0 as isize;
        } else {
            ex &= !(WS_EX_TRANSPARENT.0 as isize);
        }
        SetWindowLongPtrW(h, GWL_EXSTYLE, ex);
    }
}

fn pump(ms: u64) {
    let end = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < end {
        // SAFETY: standard message pump on the creating thread.
        unsafe {
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

pub fn run(mon: Mon) -> String {
    let mut out = String::new();
    let fg_before = probe::foreground();
    // SAFETY: Win32 window creation on this thread; every handle is destroyed below.
    unsafe {
        let hi = GetModuleHandleW(None).unwrap_or_default();
        let class = w!("DwSpikeNative");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: hi.into(),
            lpszClassName: class,
            hbrBackground: CreateSolidBrush(windows::Win32::Foundation::COLORREF(0x00c8_6414)),
            ..Default::default()
        };
        RegisterClassExW(&wc);
        let t0 = Instant::now();
        let h = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            class,
            w!("spike"),
            WS_POPUP,
            mon.rect.left,
            mon.rect.top,
            mon.width(),
            mon.height(),
            None,
            None,
            Some(hi.into()),
            None,
        )
        .expect("create window");
        TILE_RIGHT.store(mon.rect.left + mon.width() / 2, Ordering::Relaxed);
        let _ = SetLayeredWindowAttributes(h, Default::default(), 90, LWA_ALPHA);
        let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
        let _ = SetWindowPos(
            h,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
        let _ = UpdateWindow(h);
        let _ = writeln!(out, "create+show took {} ms", t0.elapsed().as_millis());
        pump(300);

        out += &probe::report("native, idle (click-through)", h, &mon, fg_before);

        // Interactive: drag active, tiles accept hits.
        INTERACTIVE.store(true, Ordering::Relaxed);
        let t1 = Instant::now();
        set_click_through(h, false);
        let _ = writeln!(
            out,
            "switch to interactive took {} us",
            t1.elapsed().as_micros()
        );
        pump(100);
        out += &probe::report("native, interactive (drag active)", h, &mon, fg_before);

        // Back to idle.
        INTERACTIVE.store(false, Ordering::Relaxed);
        set_click_through(h, true);
        pump(100);
        out += &probe::report("native, idle again", h, &mon, fg_before);

        // Transparency: the idle overlay is alpha blended, so sample a pixel
        // in the right half with the overlay shown and hidden (informational).
        let (px, py) = (
            mon.rect.left + 3 * mon.width() / 4,
            mon.rect.top + mon.height() / 2,
        );
        let shown = probe::screen_pixel(px, py);
        let _ = ShowWindow(h, SW_HIDE);
        pump(250);
        let hidden = probe::screen_pixel(px, py);
        let _ = writeln!(
            out,
            "pixel shown={shown:#08x} hidden={hidden:#08x} (alpha 90/255 tint expected to differ)"
        );
        let _ = DestroyWindow(h);
        pump(50);
    }
    out
}
