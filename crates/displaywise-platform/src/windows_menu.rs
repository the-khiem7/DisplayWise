//! Icons on native menu items (Windows): each item gets a 32-bit
//! premultiplied bitmap of a drawn icon as its item bitmap (`hbmpItem`),
//! sized for the DPI of the display the menu opens on and tinted with the
//! system menu text colour, so the system keeps drawing the menu, its text,
//! its keyboard handling and its accessibility.
//!
//! Item bitmaps were chosen over owner-drawn items: the menu stays a system
//! menu, and the icon is rasterised at the pixel size of the display (16 at
//! 100 percent, 32 at 200 percent) instead of being scaled.

use crate::icons;
use windows::Win32::Graphics::Gdi::{
    CreateDIBSection, DeleteObject, GetSysColor, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    COLOR_GRAYTEXT, COLOR_MENUTEXT, DIB_RGB_COLORS, HBITMAP,
};
use windows::Win32::UI::HiDpi::GetSystemMetricsForDpi;
use windows::Win32::UI::WindowsAndMessaging::{
    SetMenuItemInfoW, HMENU, MENUITEMINFOW, MIIM_BITMAP, SM_CXSMICON,
};

/// The bitmaps set on a menu; they are deleted when this is dropped, which
/// must happen after the menu itself is gone or has other bitmaps.
#[derive(Default)]
pub struct MenuBitmaps(Vec<HBITMAP>);

// SAFETY: the bitmaps are plain GDI handles owned by this value only.
unsafe impl Send for MenuBitmaps {}

impl Drop for MenuBitmaps {
    fn drop(&mut self) {
        for b in self.0.drain(..) {
            // SAFETY: bitmaps created here and no longer used.
            unsafe {
                let _ = DeleteObject(b.into());
            }
        }
    }
}

/// The icon size of a menu item at a DPI, in pixels (small icon metric).
pub fn icon_px(dpi: u32) -> u32 {
    // SAFETY: a read of a system metric.
    let v = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, dpi) };
    if v > 0 {
        v as u32
    } else {
        (16 * dpi).div_ceil(96)
    }
}

fn sys_rgb(index: windows::Win32::Graphics::Gdi::SYS_COLOR_INDEX) -> (u8, u8, u8) {
    // SAFETY: a read of a system colour (0x00BBGGRR).
    let c = unsafe { GetSysColor(index) };
    (
        (c & 0xff) as u8,
        ((c >> 8) & 0xff) as u8,
        ((c >> 16) & 0xff) as u8,
    )
}

fn bitmap(bgra: &[u8], px: u32) -> Option<HBITMAP> {
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: px as i32,
            // negative: top row first
            biHeight: -(px as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
    // SAFETY: a DIB section of px by px 32-bit pixels; the copy stays inside it.
    unsafe {
        let hbm = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        if bits.is_null() {
            let _ = DeleteObject(hbm.into());
            return None;
        }
        std::ptr::copy_nonoverlapping(bgra.as_ptr(), bits as *mut u8, bgra.len());
        Some(hbm)
    }
}

/// Sets the icon of each item of a menu by its position. `items` holds the
/// position, the icon name and whether the item is enabled (a disabled item
/// gets its icon in the system grey text colour).
///
/// # Safety
/// `hmenu` is a valid menu handle of this process.
pub unsafe fn set_icons(hmenu: isize, items: &[(u32, &str, bool)], dpi: u32) -> MenuBitmaps {
    let px = icon_px(dpi);
    let text = sys_rgb(COLOR_MENUTEXT);
    let grey = sys_rgb(COLOR_GRAYTEXT);
    let mut out = MenuBitmaps::default();
    for &(pos, name, enabled) in items {
        let Some(bgra) = icons::menu_bitmap(name, px, if enabled { text } else { grey }) else {
            continue;
        };
        let Some(hbm) = bitmap(&bgra, px) else {
            continue;
        };
        let info = MENUITEMINFOW {
            cbSize: std::mem::size_of::<MENUITEMINFOW>() as u32,
            fMask: MIIM_BITMAP,
            hbmpItem: hbm,
            ..Default::default()
        };
        if SetMenuItemInfoW(HMENU(hmenu as *mut _), pos, true, &info).is_ok() {
            out.0.push(hbm);
        } else {
            let _ = DeleteObject(hbm.into());
        }
    }
    out
}
