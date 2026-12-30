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

/// The colours the menu icons are tinted with: the menu text colour, and
/// the grey text colour for a disabled item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuColours {
    pub text: (u8, u8, u8),
    pub disabled: (u8, u8, u8),
}

impl MenuColours {
    /// The colours the system draws menu text in now (`COLOR_MENUTEXT` and
    /// `COLOR_GRAYTEXT`). A read only.
    pub fn system() -> MenuColours {
        MenuColours {
            text: sys_rgb(COLOR_MENUTEXT),
            disabled: sys_rgb(COLOR_GRAYTEXT),
        }
    }

    /// The tint of an item icon.
    pub fn tint(&self, enabled: bool) -> (u8, u8, u8) {
        if enabled {
            self.text
        } else {
            self.disabled
        }
    }
}

/// The premultiplied BGRA pixels of an item icon, `px` square, tinted for
/// the item's state.
pub fn item_pixels(name: &str, px: u32, enabled: bool, colours: &MenuColours) -> Option<Vec<u8>> {
    icons::menu_bitmap(name, px, colours.tint(enabled))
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
/// gets its icon in the system grey text colour). The colours are read from
/// the system here, when the menu is built.
///
/// # Safety
/// `hmenu` is a valid menu handle of this process.
pub unsafe fn set_icons(hmenu: isize, items: &[(u32, &str, bool)], dpi: u32) -> MenuBitmaps {
    let colours = MenuColours::system();
    let px = icon_px(dpi);
    let mut out = MenuBitmaps::default();
    for &(pos, name, enabled) in items {
        let Some(bgra) = item_pixels(name, px, enabled, &colours) else {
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The colour of the most opaque pixel, unpremultiplied, as RGB.
    fn ink(bgra: &[u8]) -> (u8, u8, u8) {
        let p = bgra
            .as_chunks::<4>()
            .0
            .iter()
            .max_by_key(|p| p[3])
            .expect("pixels");
        assert_eq!(p[3], 255, "the icon has a solid stroke");
        (p[2], p[1], p[0])
    }

    #[test]
    fn icons_take_the_menu_text_colour_given_for_light_and_dark_menus() {
        let light = MenuColours {
            text: (0, 0, 0),
            disabled: (0x6d, 0x6d, 0x6d),
        };
        let dark = MenuColours {
            text: (0xff, 0xff, 0xff),
            disabled: (0x9d, 0x9d, 0x9d),
        };
        for c in [light, dark] {
            let on = item_pixels("settings", 32, true, &c).unwrap();
            let off = item_pixels("settings", 32, false, &c).unwrap();
            assert_eq!(ink(&on), c.text);
            assert_eq!(ink(&off), c.disabled);
            // only the tint differs: the same shape and coverage
            let alpha = |v: &[u8]| {
                v.as_chunks::<4>()
                    .0
                    .iter()
                    .map(|p| p[3])
                    .collect::<Vec<_>>()
            };
            assert_eq!(alpha(&on), alpha(&off));
        }
        assert!(item_pixels("nope", 16, true, &light).is_none());
    }

    #[test]
    fn the_system_colours_are_read_and_used_as_given() {
        let c = MenuColours::system();
        assert_eq!(c.tint(true), c.text);
        assert_eq!(c.tint(false), c.disabled);
    }
}
