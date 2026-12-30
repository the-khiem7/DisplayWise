//! Native layered windows of the window switcher (Windows only).
//!
//! A [`Surface`] is a borderless, top-most window that is never activated, has
//! no taskbar entry and lets every click through. It shows a premultiplied
//! image with per-pixel alpha (`UpdateLayeredWindow`), so rounded cards and
//! soft shadows blend with the desktop. One surface carries the panel next to
//! the dragged window and one carries the number badge of each display.
//!
//! A surface belongs to the thread that creates it. That thread must pump
//! messages (see [`pump_messages`]) and drop the surface. The windows exist
//! only while a window is being dragged, so nothing here can block a click
//! while idle.

use crate::geometry::PxRect;
use crate::panel_render::{
    badge_surface, panel_surface, render_badge, render_panel, render_preview, PanelView, Theme,
};
use crate::raster::{Canvas, Mask};
use crate::switcher_panel::PanelGeometry;
use crate::{PlatformError, Result};
use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, GetDC,
    GetTextExtentPoint32W, ReleaseDC, SelectObject, SetBkMode, SetTextColor, TextOutW,
    AC_SRC_ALPHA, AC_SRC_OVER, ANTIALIASED_QUALITY, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    BLENDFUNCTION, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DIB_RGB_COLORS, FF_DONTCARE, FW_BOLD,
    OUT_DEFAULT_PRECIS, TRANSPARENT, VARIABLE_PITCH,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, PeekMessageW,
    RegisterClassExW, SetWindowPos, ShowWindow, TranslateMessage, UpdateLayeredWindow,
    HTTRANSPARENT, HWND_TOPMOST, MSG, PM_REMOVE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_HIDE,
    SW_SHOWNOACTIVATE, ULW_ALPHA, WM_NCHITTEST, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

/// Window class of every window this module creates. The drag watcher ignores it.
pub const CLASS_NAME: &str = crate::drag::OVERLAY_CLASS;

fn os_err(what: &str, e: impl std::fmt::Display) -> PlatformError {
    PlatformError::Os(format!("{what} failed: {e}"))
}

unsafe extern "system" fn wndproc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_NCHITTEST {
        return LRESULT(HTTRANSPARENT as isize);
    }
    DefWindowProcW(h, msg, wp, lp)
}

/// A click-through layered window that shows a premultiplied image.
pub struct Surface {
    hwnd: HWND,
}

impl Surface {
    /// Creates a hidden surface with a window title (used by tests and
    /// diagnostics to tell the surfaces apart).
    pub fn new(title: &str) -> Result<Self> {
        let title: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: plain Win32 window creation with a class registered here.
        unsafe {
            let hi = GetModuleHandleW(None).map_err(|e| os_err("GetModuleHandle", e))?;
            let class = w!("DisplayWiseOverlay");
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(wndproc),
                hInstance: hi.into(),
                lpszClassName: class,
                ..Default::default()
            };
            // A second registration of the same class fails harmlessly.
            RegisterClassExW(&wc);
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_TOPMOST
                    | WS_EX_NOACTIVATE
                    | WS_EX_TOOLWINDOW,
                class,
                windows::core::PCWSTR(title.as_ptr()),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                Some(hi.into()),
                None,
            )
            .map_err(|e| os_err("CreateWindowEx", e))?;
            Ok(Self { hwnd })
        }
    }

    /// Handle of the window, for diagnostics.
    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    /// Puts the image at `rect` (screen pixels) and shows the result. The
    /// canvas must have the size of the rectangle.
    pub fn set_image(&self, rect: PxRect, canvas: &Canvas) -> Result<()> {
        update_layered(self.hwnd, rect, canvas, 255)
    }

    /// Shows the surface without taking focus and keeps it top-most.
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

    /// Hides the surface.
    pub fn hide(&self) {
        // SAFETY: our own window.
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: destroys our window on its own thread.
        unsafe {
            let _ = DestroyWindow(self.hwnd);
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

/// True when the system app mode is light (`AppsUseLightTheme`). Light when the
/// value cannot be read.
pub fn apps_use_light_theme() -> bool {
    let mut value = 1u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    // SAFETY: out pointers are valid for the call.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut value as *mut u32 as *mut _),
            Some(&mut size),
        )
    };
    status.is_err() || value != 0
}

/// Shows a premultiplied canvas on a layered window at `rect` (screen
/// pixels) with an overall opacity (`alpha`, 255 is opaque). The canvas must
/// have the size of the rectangle.
pub fn update_layered(hwnd: HWND, rect: PxRect, canvas: &Canvas, alpha: u8) -> Result<()> {
    let (w, h) = (canvas.width as i32, canvas.height as i32);
    if w <= 0 || h <= 0 {
        return Ok(());
    }
    // SAFETY: a memory bitmap is created, filled from the canvas, handed to
    // the layered window and released again; every handle is freed.
    unsafe {
        let screen = GetDC(None);
        let mem = CreateCompatibleDC(Some(screen));
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let bmp = CreateDIBSection(Some(mem), &info, DIB_RGB_COLORS, &mut bits, None, 0);
        let result = match bmp {
            Ok(bmp) if !bits.is_null() => {
                std::ptr::copy_nonoverlapping(
                    canvas.pixels.as_ptr(),
                    bits as *mut u32,
                    canvas.pixels.len(),
                );
                let old = SelectObject(mem, bmp.into());
                let dst = POINT {
                    x: rect.left,
                    y: rect.top,
                };
                let size = SIZE { cx: w, cy: h };
                let src = POINT { x: 0, y: 0 };
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: alpha,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };
                let r = UpdateLayeredWindow(
                    hwnd,
                    Some(screen),
                    Some(&dst),
                    Some(&size),
                    Some(mem),
                    Some(&src),
                    COLORREF(0),
                    Some(&blend),
                    ULW_ALPHA,
                );
                SelectObject(mem, old);
                let _ = DeleteObject(bmp.into());
                r.map_err(|e| os_err("UpdateLayeredWindow", e))
            }
            Ok(bmp) => {
                let _ = DeleteObject(bmp.into());
                Err(PlatformError::Os("no pixel memory for the surface".into()))
            }
            Err(e) => Err(os_err("CreateDIBSection", e)),
        };
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
        result
    }
}

/// True when GDI gives the face `name` itself, not a substitute.
fn face_exists(name: &str) -> bool {
    let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
    // SAFETY: a private memory DC; the font is selected, its face read back
    // and everything released.
    unsafe {
        let mem = CreateCompatibleDC(None);
        let font = CreateFontW(
            -14,
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            ANTIALIASED_QUALITY,
            (VARIABLE_PITCH.0 | FF_DONTCARE.0) as u32,
            windows::core::PCWSTR(wide.as_ptr()),
        );
        let old = SelectObject(mem, font.into());
        let mut buf = [0u16; 64];
        let n = windows::Win32::Graphics::Gdi::GetTextFaceW(mem, Some(&mut buf));
        SelectObject(mem, old);
        let _ = DeleteObject(font.into());
        let _ = DeleteDC(mem);
        let n = (n.max(1) as usize - 1).min(63);
        String::from_utf16_lossy(&buf[..n]).eq_ignore_ascii_case(name)
    }
}

/// The face and the GDI weight for a text weight. GDI lists the named
/// instances of `Segoe UI Variable` as faces of their own (`Segoe UI
/// Variable Text Semibold`), and the static `Segoe UI` has its semibold as a
/// face of its own too; asking a face for a weight it does not have makes
/// GDI embolden the regular one, which looks bold. Read once per weight.
fn text_face(weight: u16) -> (&'static [u16], i32) {
    use std::sync::OnceLock;
    static FACES: [OnceLock<(Vec<u16>, i32)>; 3] =
        [OnceLock::new(), OnceLock::new(), OnceLock::new()];
    let bucket = match weight {
        0..=499 => 0,
        500..=649 => 1,
        _ => 2,
    };
    let (face, w) = FACES[bucket].get_or_init(|| {
        let candidates: &[(&str, i32)] = match bucket {
            0 => &[("Segoe UI Variable Text", 400), ("Segoe UI", 400)],
            1 => &[
                ("Segoe UI Variable Text Semibold", 600),
                ("Segoe UI Semibold", 600),
                ("Segoe UI", 600),
            ],
            _ => &[("Segoe UI Variable Text", 700), ("Segoe UI", 700)],
        };
        let (name, w) = candidates
            .iter()
            .find(|(n, _)| face_exists(n))
            .copied()
            .unwrap_or(candidates[candidates.len() - 1]);
        (name.encode_utf16().chain(Some(0)).collect(), w)
    });
    (face.as_slice(), *w)
}

/// The face names the panel text uses for regular, semibold and bold, for
/// the evidence notes.
pub fn text_faces() -> [String; 3] {
    [400u16, 600, 700].map(|w| {
        let (face, _) = text_face(w);
        String::from_utf16_lossy(&face[..face.len() - 1])
    })
}
/// Coverage mask of one line of text in the panel font: `px` is the em size
/// in pixels, `weight` 100 to 900. The mask is as wide as the advance and as
/// tall as the font cell (ascent plus descent); it is not cropped to the ink,
/// so lines of one style share their baseline. Grey-scale anti-aliasing.
pub fn text_line(text: &str, px: i32, weight: u16) -> Mask {
    let empty = Mask {
        width: 0,
        height: 0,
        data: Vec::new(),
    };
    let wide: Vec<u16> = text.encode_utf16().collect();
    if wide.is_empty() || px <= 0 {
        return empty;
    }
    // SAFETY: a private memory device context and a DIB section, all released.
    unsafe {
        let (face, gdi_weight) = text_face(weight);
        let mem = CreateCompatibleDC(None);
        let font = CreateFontW(
            -px,
            0,
            0,
            0,
            gdi_weight,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            ANTIALIASED_QUALITY,
            (VARIABLE_PITCH.0 | FF_DONTCARE.0) as u32,
            windows::core::PCWSTR(face.as_ptr()),
        );
        let old_font = SelectObject(mem, font.into());
        let mut extent = SIZE::default();
        let _ = GetTextExtentPoint32W(mem, &wide, &mut extent);
        let (w, h) = (extent.cx.max(1), extent.cy.max(1));
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let mask = match CreateDIBSection(Some(mem), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
            Ok(bmp) if !bits.is_null() => {
                let old = SelectObject(mem, bmp.into());
                SetBkMode(mem, TRANSPARENT);
                SetTextColor(mem, COLORREF(0x00ff_ffff));
                let _ = TextOutW(mem, 0, 0, &wide);
                let pixels = std::slice::from_raw_parts(bits as *const u32, (w * h) as usize);
                let data = pixels.iter().map(|p| (p & 0xff) as u8).collect();
                SelectObject(mem, old);
                let _ = DeleteObject(bmp.into());
                Mask {
                    width: w as usize,
                    height: h as usize,
                    data,
                }
            }
            Ok(bmp) => {
                let _ = DeleteObject(bmp.into());
                empty.clone()
            }
            Err(_) => empty.clone(),
        };
        SelectObject(mem, old_font);
        let _ = DeleteObject(font.into());
        let _ = DeleteDC(mem);
        mask
    }
}

/// Coverage mask of a text line in the system font, bold, `px` pixels tall.
/// The mask is cropped to the ink so centring it centres what is seen.
pub fn text_mask(text: &str, px: i32) -> Mask {
    let empty = Mask {
        width: 0,
        height: 0,
        data: Vec::new(),
    };
    let wide: Vec<u16> = text.encode_utf16().collect();
    if wide.is_empty() || px <= 0 {
        return empty;
    }
    // SAFETY: a private memory device context and a DIB section, all released.
    unsafe {
        let mem = CreateCompatibleDC(None);
        let font = CreateFontW(
            -px,
            0,
            0,
            0,
            FW_BOLD.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            ANTIALIASED_QUALITY,
            (VARIABLE_PITCH.0 | FF_DONTCARE.0) as u32,
            w!("Segoe UI"),
        );
        let old_font = SelectObject(mem, font.into());
        let mut extent = SIZE::default();
        let _ = GetTextExtentPoint32W(mem, &wide, &mut extent);
        let (w, h) = (extent.cx + 4, extent.cy + 4);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let mask = match CreateDIBSection(Some(mem), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
            Ok(bmp) if !bits.is_null() && w > 0 && h > 0 => {
                let old = SelectObject(mem, bmp.into());
                SetBkMode(mem, TRANSPARENT);
                SetTextColor(mem, COLORREF(0x00ff_ffff));
                let _ = TextOutW(mem, 2, 2, &wide);
                let pixels = std::slice::from_raw_parts(bits as *const u32, (w * h) as usize);
                let cov = |x: i32, y: i32| (pixels[(y * w + x) as usize] & 0xff) as u8;
                let (mut x0, mut y0, mut x1, mut y1) = (w, h, -1, -1);
                for y in 0..h {
                    for x in 0..w {
                        if cov(x, y) > 0 {
                            x0 = x0.min(x);
                            y0 = y0.min(y);
                            x1 = x1.max(x);
                            y1 = y1.max(y);
                        }
                    }
                }
                let out = if x1 < x0 {
                    empty.clone()
                } else {
                    let (cw, ch) = ((x1 - x0 + 1) as usize, (y1 - y0 + 1) as usize);
                    let mut data = Vec::with_capacity(cw * ch);
                    for y in y0..=y1 {
                        for x in x0..=x1 {
                            data.push(cov(x, y));
                        }
                    }
                    Mask {
                        width: cw,
                        height: ch,
                        data,
                    }
                };
                SelectObject(mem, old);
                let _ = DeleteObject(bmp.into());
                out
            }
            Ok(bmp) => {
                let _ = DeleteObject(bmp.into());
                empty.clone()
            }
            Err(_) => empty.clone(),
        };
        SelectObject(mem, old_font);
        let _ = DeleteObject(font.into());
        let _ = DeleteDC(mem);
        mask
    }
}

/// Draws the panel on a surface and shows it.
pub fn draw_panel(
    surface: &Surface,
    geom: &PanelGeometry,
    view: &PanelView,
    theme: &Theme,
) -> Result<()> {
    let canvas = render_panel(geom, view, theme, &text_mask);
    surface.set_image(panel_surface(geom), &canvas)
}

/// Draws the number badge of a display on a surface. `badge` is the badge
/// rectangle (see `switcher_panel::badge_rect`).
pub fn draw_badge(
    surface: &Surface,
    badge: PxRect,
    number: u32,
    lit: bool,
    dpi: u32,
    theme: &Theme,
) -> Result<()> {
    let canvas = render_badge(number, lit, dpi, theme, &text_mask);
    surface.set_image(badge_surface(badge, dpi), &canvas)
}

/// Draws a target preview filling `rect` (screen pixels) on a surface and shows it.
pub fn draw_preview(surface: &Surface, rect: PxRect, dpi: u32, theme: &Theme) -> Result<()> {
    let canvas = render_preview(
        rect.width().max(1) as u32,
        rect.height().max(1) as u32,
        dpi,
        theme,
    );
    surface.set_image(rect, &canvas)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::switcher_panel::{panel_geometry, DisplayArea};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, GetWindowRect, IsWindowVisible, GWL_EXSTYLE,
    };

    #[test]
    fn text_mask_has_ink_and_is_cropped() {
        let m = text_mask("8", 40);
        assert!(m.width > 8 && m.height > 20, "{}x{}", m.width, m.height);
        assert!(m.data.iter().any(|c| *c > 200));
        assert!(m.data.contains(&0));
        let wide = text_mask("88", 40);
        assert!(wide.width > m.width);
        assert_eq!(text_mask("", 40).width, 0);
    }

    #[test]
    fn text_line_keeps_the_font_cell_and_the_advance() {
        let a = text_line("Ag", 14, 600);
        let b = text_line("ii", 14, 600);
        assert_eq!(a.height, b.height, "one style, one line cell");
        assert!(a.height >= 16 && a.height <= 22, "{}", a.height);
        assert!(a.width > b.width);
        assert!(a.data.iter().any(|c| *c > 200));
        let bold = text_line("Display mode", 12, 700);
        let thin = text_line("Display mode", 12, 400);
        let ink = |m: &Mask| m.data.iter().map(|c| *c as u32).sum::<u32>();
        assert!(ink(&bold) > ink(&thin));
        assert_eq!(text_line("", 14, 400).width, 0);
    }

    #[test]
    fn surface_is_click_through_no_activate_topmost_and_sized_by_its_image() {
        let s = Surface::new("DisplayWise test surface").expect("create");
        let area = DisplayArea {
            number: 1,
            monitor: PxRect::from_size(0, 0, 1920, 1080),
            work: PxRect::from_size(0, 0, 1920, 1080),
            dpi: 96,
        };
        let g = panel_geometry(&[area], (900, 300), PxRect::from_size(600, 400, 700, 500)).unwrap();
        let view = PanelView {
            numbers: vec![1],
            target: 0,
            hot: None,
        };
        draw_panel(&s, &g, &view, &Theme::LIGHT).expect("draw");
        s.show();
        pump_messages();
        // SAFETY: reads styles and the rectangle of our own window.
        unsafe {
            let ex = GetWindowLongPtrW(s.hwnd(), GWL_EXSTYLE) as u32;
            for flag in [
                WS_EX_LAYERED,
                WS_EX_TRANSPARENT,
                WS_EX_NOACTIVATE,
                WS_EX_TOOLWINDOW,
                WS_EX_TOPMOST,
            ] {
                assert!(ex & flag.0 != 0, "missing style {flag:?}");
            }
            assert!(IsWindowVisible(s.hwnd()).as_bool());
            let mut r = windows::Win32::Foundation::RECT::default();
            GetWindowRect(s.hwnd(), &mut r).unwrap();
            let want = panel_surface(&g);
            assert_eq!((r.left, r.top), (want.left, want.top));
            assert_eq!(
                (r.right - r.left, r.bottom - r.top),
                (want.width(), want.height())
            );
            let hit = windows::Win32::UI::WindowsAndMessaging::SendMessageW(
                s.hwnd(),
                WM_NCHITTEST,
                Some(WPARAM(0)),
                Some(LPARAM(0)),
            );
            assert_eq!(hit.0, HTTRANSPARENT as isize);
        }
        s.hide();
        assert!(!unsafe { IsWindowVisible(s.hwnd()) }.as_bool());
    }

    #[test]
    fn theme_value_can_be_read() {
        // Either mode is fine; the call must not panic.
        let _ = apps_use_light_theme();
    }
}
