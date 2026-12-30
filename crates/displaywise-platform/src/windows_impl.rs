use crate::geometry::PxRect;
use crate::{
    autostart_command, autostart_matches, windows_apps, windows_drag, DisplayInfo, DragEvent,
    DragWatch, Platform, PlatformError, Result, WindowId, AUTOSTART_NAME,
};
use std::sync::mpsc::Receiver;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, LPARAM, RECT, TRUE};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ,
};
use windows::Win32::UI::HiDpi::{
    GetDpiForMonitor, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    MDT_EFFECTIVE_DPI,
};
use windows::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;

const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");

/// Windows implementation of [`Platform`].
pub struct WindowsPlatform;

fn os_error(what: &str, code: impl std::fmt::Display) -> PlatformError {
    PlatformError::Os(format!("{what} failed: {code}"))
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Opens the Run key with the requested access; the caller closes it.
fn open_run_key(access: windows::Win32::System::Registry::REG_SAM_FLAGS) -> Result<HKEY> {
    let mut key = HKEY::default();
    // SAFETY: `key` is a valid out pointer and RUN_KEY is a static wide string.
    let status = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY, None, access, &mut key) };
    if status == ERROR_SUCCESS {
        Ok(key)
    } else {
        Err(os_error("opening the Run key", status.0))
    }
}

impl Platform for WindowsPlatform {
    fn init_process(&self) -> Result<()> {
        // SAFETY: plain call with a constant awareness context.
        unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) }
            .map_err(|e| os_error("setting DPI awareness", e))
    }

    fn displays(&self) -> Result<Vec<DisplayInfo>> {
        unsafe extern "system" fn collect(
            monitor: HMONITOR,
            _dc: HDC,
            _rect: *mut RECT,
            data: LPARAM,
        ) -> windows::core::BOOL {
            // SAFETY: `data` is the address of the Vec passed by `displays`.
            let list = unsafe { &mut *(data.0 as *mut Vec<DisplayInfo>) };
            let mut info = MONITORINFOEXW::default();
            info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
            // SAFETY: `info` is sized and tagged as the extended structure.
            let ok = unsafe {
                GetMonitorInfoW(
                    monitor,
                    &mut info as *mut MONITORINFOEXW as *mut MONITORINFO,
                )
            };
            if ok.as_bool() {
                let r = info.monitorInfo.rcMonitor;
                let len = info
                    .szDevice
                    .iter()
                    .position(|c| *c == 0)
                    .unwrap_or(info.szDevice.len());
                let work = info.monitorInfo.rcWork;
                let (mut dpi_x, mut dpi_y) = (0u32, 0u32);
                // SAFETY: both out pointers are valid for the call.
                let dpi = match unsafe {
                    GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y)
                } {
                    Ok(()) if dpi_x > 0 => dpi_x,
                    _ => 96,
                };
                list.push(DisplayInfo {
                    name: String::from_utf16_lossy(&info.szDevice[..len]),
                    x: r.left,
                    y: r.top,
                    width: (r.right - r.left).max(0) as u32,
                    height: (r.bottom - r.top).max(0) as u32,
                    primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
                    work: PxRect {
                        left: work.left,
                        top: work.top,
                        right: work.right,
                        bottom: work.bottom,
                    },
                    dpi,
                });
            }
            TRUE
        }

        let mut list: Vec<DisplayInfo> = Vec::new();
        // SAFETY: the callback only runs during this call and `list` outlives it.
        let ok = unsafe {
            EnumDisplayMonitors(
                None,
                None,
                Some(collect),
                LPARAM(&mut list as *mut Vec<DisplayInfo> as isize),
            )
        };
        if ok.as_bool() {
            Ok(list)
        } else {
            Err(PlatformError::Os("listing displays failed".into()))
        }
    }

    fn autostart_enabled(&self) -> Result<bool> {
        let exe = std::env::current_exe().map_err(|e| PlatformError::Os(e.to_string()))?;
        let key = open_run_key(KEY_QUERY_VALUE)?;
        let name = wide(AUTOSTART_NAME);
        let mut buf = vec![0u16; 1024];
        let mut bytes = (buf.len() * 2) as u32;
        let mut kind = REG_SZ;
        // SAFETY: the buffer and its byte length describe the same allocation.
        let status = unsafe {
            RegQueryValueExW(
                key,
                PCWSTR(name.as_ptr()),
                None,
                Some(&mut kind as *mut _ as *mut _),
                Some(buf.as_mut_ptr() as *mut u8),
                Some(&mut bytes),
            )
        };
        // SAFETY: `key` was opened above.
        unsafe { RegCloseKey(key) }.ok().ok();
        if status == ERROR_FILE_NOT_FOUND {
            return Ok(false);
        }
        if status != ERROR_SUCCESS {
            return Err(os_error("reading the autostart entry", status.0));
        }
        let units = (bytes as usize / 2).min(buf.len());
        let end = buf[..units].iter().position(|c| *c == 0).unwrap_or(units);
        Ok(autostart_matches(
            &String::from_utf16_lossy(&buf[..end]),
            &exe,
        ))
    }

    fn set_autostart(&self, enabled: bool) -> Result<()> {
        let key = open_run_key(KEY_SET_VALUE)?;
        let name = wide(AUTOSTART_NAME);
        let status = if enabled {
            let exe = std::env::current_exe().map_err(|e| PlatformError::Os(e.to_string()))?;
            let value = wide(&autostart_command(&exe));
            // SAFETY: the byte slice views the wide string for this call only.
            let bytes =
                unsafe { std::slice::from_raw_parts(value.as_ptr() as *const u8, value.len() * 2) };
            // SAFETY: `key` is open with write access.
            unsafe { RegSetValueExW(key, PCWSTR(name.as_ptr()), None, REG_SZ, Some(bytes)) }
        } else {
            // SAFETY: `key` is open with write access.
            unsafe { RegDeleteValueW(key, PCWSTR(name.as_ptr())) }
        };
        // SAFETY: `key` was opened above.
        unsafe { RegCloseKey(key) }.ok().ok();
        if status == ERROR_SUCCESS || (!enabled && status == ERROR_FILE_NOT_FOUND) {
            Ok(())
        } else {
            Err(os_error("writing the autostart entry", status.0))
        }
    }

    fn watch_window_drags(&self) -> Result<(DragWatch, Receiver<DragEvent>)> {
        windows_drag::watch_drags()
    }

    fn cursor_position(&self) -> Result<(i32, i32)> {
        windows_drag::cursor_position()
    }

    fn window_rect(&self, window: WindowId) -> Result<PxRect> {
        windows_drag::window_rect(window)
    }

    fn window_frame(&self, window: WindowId) -> Result<PxRect> {
        match windows_drag::visible_frame(window) {
            Some(frame) => Ok(frame),
            None => windows_drag::window_rect(window),
        }
    }

    fn is_maximized(&self, window: WindowId) -> Result<bool> {
        windows_drag::is_maximized(window)
    }

    fn place_window(&self, window: WindowId, target: PxRect) -> Result<()> {
        windows_drag::place_window(window, target)
    }

    fn maximize_window(&self, window: WindowId) -> Result<()> {
        windows_apps::maximize(window)
    }

    fn top_level_windows(&self, with_args: bool) -> Result<Vec<crate::WindowInfo>> {
        windows_apps::top_level_windows(with_args)
    }

    fn launch(&self, exe: &std::path::Path, args: &[String]) -> Result<u32> {
        windows_apps::launch(exe, args)
    }

    fn toggle_show_desktop(&self) -> Result<()> {
        crate::windows_actions::toggle_show_desktop()
    }

    fn mic_muted(&self) -> Result<bool> {
        crate::windows_actions::mic_muted()
    }

    fn set_mic_muted(&self, muted: bool) -> Result<()> {
        crate::windows_actions::set_mic_muted(muted)
    }

    fn set_projection(&self, mode: crate::ProjectionMode) -> Result<()> {
        crate::windows_actions::set_projection(mode)
    }

    fn screenshot(&self, area: PxRect, dir: &std::path::Path) -> Result<std::path::PathBuf> {
        crate::windows_actions::screenshot(area, dir)
    }

    fn projection_mode(&self) -> Result<crate::ProjectionMode> {
        crate::windows_actions::projection_mode()
    }

    fn open_screen_recorder(&self) -> Result<()> {
        crate::windows_actions::open_screen_recorder()
    }

    fn set_cursor_clip(&self, rect: Option<PxRect>) -> Result<()> {
        crate::windows_cursor::set_clip(rect)
    }

    fn cursor_clip(&self) -> Result<PxRect> {
        crate::windows_cursor::clip()
    }

    fn virtual_desktop(&self) -> Result<PxRect> {
        crate::windows_cursor::virtual_desktop()
    }

    fn show_cursor_highlight(&self, center: (i32, i32), display: PxRect, dpi: u32) -> Result<()> {
        crate::highlight::Ring::start(center, display, dpi).map(|_| ())
    }

    fn show_toast(&self, toast: crate::toast::ToastSpec) -> Result<()> {
        crate::toast_host::show(toast)
    }

    fn set_toast_avoid(&self, rect: Option<PxRect>) {
        crate::toast_host::set_avoid(rect);
    }

    fn set_toast_handler(&self, handler: crate::toast::ToastHandler) {
        crate::toast_host::set_handler(handler);
    }

    fn identify_displays(&self, areas: &[crate::switcher_panel::DisplayArea]) -> Result<()> {
        crate::identify::show(areas.to_vec())
    }
}
