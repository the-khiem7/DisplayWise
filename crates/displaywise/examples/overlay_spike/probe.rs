//! Shared Win32 probes: monitor selection and window state checks.
//! Nothing here sends input; it only reads window and screen state.

use std::fmt::Write as _;
use windows::core::BOOL;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, TRUE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetDC, GetMonitorInfoW, GetPixel, ReleaseDC, HDC, HMONITOR, MONITORINFO,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    GetAncestor, GetClassNameW, GetForegroundWindow, GetTopWindow, GetWindow, GetWindowLongPtrW,
    GetWindowRect, IsWindowVisible, SendMessageW, WindowFromPoint, GA_ROOT, GWL_EXSTYLE,
    GW_HWNDNEXT, MONITORINFOF_PRIMARY, WM_NCHITTEST, WS_EX_APPWINDOW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
};

/// One display as seen by the spike, in physical pixels.
#[derive(Clone, Copy, Debug)]
pub struct Mon {
    pub rect: RECT,
    pub dpi: u32,
    pub primary: bool,
}

impl Mon {
    pub fn width(&self) -> i32 {
        self.rect.right - self.rect.left
    }
    pub fn height(&self) -> i32 {
        self.rect.bottom - self.rect.top
    }
    pub fn scale_percent(&self) -> u32 {
        self.dpi * 100 / 96
    }
}

unsafe extern "system" fn collect(h: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
    let list = &mut *(data.0 as *mut Vec<Mon>);
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if GetMonitorInfoW(h, &mut info).as_bool() {
        let (mut x, mut y) = (96u32, 96u32);
        let _ = GetDpiForMonitor(h, MDT_EFFECTIVE_DPI, &mut x, &mut y);
        list.push(Mon {
            rect: info.rcMonitor,
            dpi: x,
            primary: info.dwFlags & MONITORINFOF_PRIMARY != 0,
        });
    }
    TRUE
}

pub fn monitors() -> Vec<Mon> {
    let mut list: Vec<Mon> = Vec::new();
    // SAFETY: the callback only runs during this call and `list` outlives it.
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(collect),
            LPARAM(&mut list as *mut _ as isize),
        );
    }
    list
}

/// Secondary display if present, else the primary one.
pub fn target(list: &[Mon]) -> Mon {
    list.iter()
        .find(|m| !m.primary)
        .or_else(|| list.first())
        .copied()
        .expect("no display")
}

pub fn describe_displays(list: &[Mon]) -> String {
    let mut s = String::new();
    for (i, m) in list.iter().enumerate() {
        let _ = writeln!(
            s,
            "display {i}: {}x{} px at ({}, {}), dpi {} ({}%), primary={}",
            m.width(),
            m.height(),
            m.rect.left,
            m.rect.top,
            m.dpi,
            m.scale_percent(),
            m.primary
        );
    }
    s
}

fn class_of(h: HWND) -> String {
    let mut buf = [0u16; 128];
    // SAFETY: buffer is valid for its length.
    let n = unsafe { GetClassNameW(h, &mut buf) } as usize;
    String::from_utf16_lossy(&buf[..n])
}

fn ex_style(h: HWND) -> u32 {
    // SAFETY: plain query on a window handle.
    unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 }
}

fn name_of(h: HWND, me: HWND) -> String {
    if h.0.is_null() {
        "none".into()
    } else if h == me {
        "the overlay".into()
    } else {
        format!("other window of class {}", class_of(h))
    }
}

/// Reads the pixel of the whole screen at a physical point.
pub fn screen_pixel(x: i32, y: i32) -> u32 {
    // SAFETY: the screen DC is released before returning.
    unsafe {
        let dc = GetDC(None);
        let c = GetPixel(dc, x, y).0;
        ReleaseDC(None, dc);
        c
    }
}

pub fn foreground() -> HWND {
    // SAFETY: plain query.
    unsafe { GetForegroundWindow() }
}

/// Result of the WM_NCHITTEST probe: sends the query to the window itself.
pub fn nc_hit(h: HWND, x: i32, y: i32) -> isize {
    let lp = ((y as u16 as isize) << 16) | (x as u16 as isize);
    // SAFETY: WM_NCHITTEST carries no pointers; the window belongs to this thread.
    unsafe { SendMessageW(h, WM_NCHITTEST, Some(WPARAM(0)), Some(LPARAM(lp))).0 }
}

fn hit_name(code: isize) -> String {
    match code {
        -1 => "HTTRANSPARENT".into(),
        -2 => "HTERROR".into(),
        0 => "HTNOWHERE".into(),
        1 => "HTCLIENT".into(),
        2 => "HTCAPTION".into(),
        n => format!("code {n}"),
    }
}

/// Full state report of the overlay window, as plain lines.
/// `fg_before` is the foreground window before the overlay was shown.
pub fn report(label: &str, h: HWND, mon: &Mon, fg_before: HWND) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "--- {label}");
    let mut r = RECT::default();
    // SAFETY: valid out pointer.
    unsafe {
        let _ = GetWindowRect(h, &mut r);
    }
    let same = r.left == mon.rect.left
        && r.top == mon.rect.top
        && r.right == mon.rect.right
        && r.bottom == mon.rect.bottom;
    let _ = writeln!(
        s,
        "window rect {}x{} at ({}, {}); monitor rect {}x{} at ({}, {}); equal={same}",
        r.right - r.left,
        r.bottom - r.top,
        r.left,
        r.top,
        mon.width(),
        mon.height(),
        mon.rect.left,
        mon.rect.top
    );
    // SAFETY: plain query.
    let wdpi = unsafe { GetDpiForWindow(h) };
    let _ = writeln!(s, "window dpi {wdpi}, monitor dpi {}", mon.dpi);
    let ex = ex_style(h);
    let flag = |f: u32| ex & f != 0;
    let _ = writeln!(
        s,
        "ex styles: LAYERED={} TRANSPARENT={} TOPMOST={} NOACTIVATE={} TOOLWINDOW={} APPWINDOW={}",
        flag(WS_EX_LAYERED.0),
        flag(WS_EX_TRANSPARENT.0),
        flag(WS_EX_TOPMOST.0),
        flag(WS_EX_NOACTIVATE.0),
        flag(WS_EX_TOOLWINDOW.0),
        flag(WS_EX_APPWINDOW.0)
    );
    let fg = foreground();
    let _ = writeln!(
        s,
        "foreground is overlay={}; foreground unchanged since before show={}",
        fg == h,
        fg == fg_before
    );
    // Hit tests: left half and right half centre of the monitor.
    let pts = [
        ("left-half centre", mon.rect.left + mon.width() / 4),
        ("right-half centre", mon.rect.left + 3 * mon.width() / 4),
    ];
    let y = mon.rect.top + mon.height() / 2;
    for (name, x) in pts {
        let hit = nc_hit(h, x, y);
        // SAFETY: plain query.
        let under = unsafe {
            let w = WindowFromPoint(POINT { x, y });
            if w.0.is_null() {
                w
            } else {
                GetAncestor(w, GA_ROOT)
            }
        };
        let _ = writeln!(
            s,
            "{name}: WM_NCHITTEST={}, WindowFromPoint={}",
            hit_name(hit),
            name_of(under, h)
        );
    }
    // Z-order: position of the overlay among visible top-level windows.
    let (mut idx, mut found, mut first_normal) = (0usize, None, None);
    // SAFETY: walk of the top-level z-order with plain queries.
    unsafe {
        let mut w = GetTopWindow(None).unwrap_or_default();
        while !w.0.is_null() {
            if IsWindowVisible(w).as_bool() {
                if w == h {
                    found = Some(idx);
                } else if first_normal.is_none() && ex_style(w) & WS_EX_TOPMOST.0 == 0 {
                    first_normal = Some(idx);
                }
                idx += 1;
            }
            w = GetWindow(w, GW_HWNDNEXT).unwrap_or_default();
        }
    }
    let _ = writeln!(
        s,
        "z-order: overlay index {:?}; first non-topmost visible window index {:?}; overlay above all normal windows={}",
        found,
        first_normal,
        match (found, first_normal) {
            (Some(a), Some(b)) => a < b,
            (Some(_), None) => true,
            _ => false,
        }
    );
    s
}
