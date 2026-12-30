//! The Windows values the theme reads: app mode, accent shades, high contrast
//! and animation effects. Read-only: nothing here writes a setting.

use crate::raster::Color;
use crate::theme::SystemValues;
use crate::tokens::{AccentShades, SystemColors};
use windows::core::w;
use windows::Win32::Graphics::Gdi::{
    GetSysColor, COLOR_BTNFACE, COLOR_BTNTEXT, COLOR_GRAYTEXT, COLOR_HIGHLIGHT,
    COLOR_HIGHLIGHTTEXT, COLOR_HOTLIGHT, COLOR_WINDOW, COLOR_WINDOWTEXT, SYS_COLOR_INDEX,
};
use windows::Win32::System::Registry::{
    RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RRF_RT_REG_DWORD,
};
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::WindowsAndMessaging::{
    SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION, SPI_GETHIGHCONTRAST,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
};

/// Reads the theme values from Windows each time it is asked.
#[derive(Debug, Clone, Copy, Default)]
pub struct WindowsValues;

/// The shades from the `AccentPalette` value: eight RGBA entries, from the
/// lightest shade (light 3) to the darkest (dark 3), then one more colour.
pub fn shades_from_palette(bytes: &[u8]) -> Option<AccentShades> {
    if bytes.len() < 28 {
        return None;
    }
    let at = |i: usize| Color::rgb(bytes[i * 4], bytes[i * 4 + 1], bytes[i * 4 + 2]);
    Some(AccentShades {
        light3: at(0),
        light2: at(1),
        light1: at(2),
        accent: at(3),
        dark1: at(4),
        dark2: at(5),
        dark3: at(6),
    })
}

fn sys_color(index: SYS_COLOR_INDEX) -> Color {
    // SAFETY: plain value query.
    let v = unsafe { GetSysColor(index) };
    Color::rgb(v as u8, (v >> 8) as u8, (v >> 16) as u8)
}

impl SystemValues for WindowsValues {
    fn light_mode(&self) -> Option<bool> {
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
        status.is_ok().then_some(value != 0)
    }

    fn accent_shades(&self) -> Option<AccentShades> {
        let mut bytes = [0u8; 32];
        let mut size = bytes.len() as u32;
        // SAFETY: out pointers are valid for the call and the size is the buffer size.
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Accent"),
                w!("AccentPalette"),
                RRF_RT_REG_BINARY,
                None,
                Some(bytes.as_mut_ptr() as *mut _),
                Some(&mut size),
            )
        };
        if status.is_err() {
            return None;
        }
        shades_from_palette(&bytes[..size as usize])
    }

    fn high_contrast(&self) -> Option<SystemColors> {
        let mut hc = HIGHCONTRASTW {
            cbSize: std::mem::size_of::<HIGHCONTRASTW>() as u32,
            ..Default::default()
        };
        // SAFETY: the structure is sized and outlives the call.
        unsafe {
            SystemParametersInfoW(
                SPI_GETHIGHCONTRAST,
                hc.cbSize,
                Some(&mut hc as *mut _ as *mut _),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
        }
        .ok()?;
        if !hc.dwFlags.contains(HCF_HIGHCONTRASTON) {
            return None;
        }
        Some(SystemColors {
            window: sys_color(COLOR_WINDOW),
            window_text: sys_color(COLOR_WINDOWTEXT),
            highlight: sys_color(COLOR_HIGHLIGHT),
            highlight_text: sys_color(COLOR_HIGHLIGHTTEXT),
            gray_text: sys_color(COLOR_GRAYTEXT),
            hot_track: sys_color(COLOR_HOTLIGHT),
            button_face: sys_color(COLOR_BTNFACE),
            button_text: sys_color(COLOR_BTNTEXT),
        })
    }

    fn animations(&self) -> Option<bool> {
        let mut on = windows::core::BOOL(1);
        // SAFETY: the out value outlives the call.
        unsafe {
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                Some(&mut on as *mut _ as *mut _),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
        }
        .ok()?;
        Some(on.as_bool())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::SYSTEM_SAMPLE_SHADES;

    #[test]
    fn the_default_blue_palette_gives_the_sample_shades() {
        // The value Windows stores for its default blue accent.
        let hex = "a6d8ff0076b9ed00429ce3000078d400005a9e000042750000264200f7630c00";
        let bytes: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect();
        assert_eq!(shades_from_palette(&bytes), Some(SYSTEM_SAMPLE_SHADES));
        assert_eq!(shades_from_palette(&bytes[..20]), None);
    }
}
