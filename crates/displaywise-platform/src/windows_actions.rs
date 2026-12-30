//! Windows implementation of the quick panel actions.

use crate::capture::{encode_png_bgra, unique_path, Stamp};
use crate::geometry::PxRect;
use crate::projection::{self, ProjectionMode};
use crate::{PlatformError, Result};
use std::path::{Path, PathBuf};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CAPTUREBLT, DIB_RGB_COLORS,
    SRCCOPY,
};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eCapture, eConsole, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::Shell::{IShellDispatch4, Shell, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// Shell address of the OS screen capture app, which also records the screen.
const RECORDER_TARGET: PCWSTR = w!("shell:AppsFolder\\Microsoft.ScreenSketch_8wekyb3d8bbwe!App");

fn os_error(what: &str, e: impl std::fmt::Display) -> PlatformError {
    PlatformError::Os(format!("{what} failed: {e}"))
}

/// Keeps COM initialized on this thread for the length of a call.
struct ComScope(bool);

impl ComScope {
    fn enter() -> Result<ComScope> {
        // SAFETY: plain initialization of the calling thread.
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        if hr.is_ok() {
            Ok(ComScope(true))
        } else if hr == RPC_E_CHANGED_MODE {
            // the thread already uses another model; COM calls still work
            Ok(ComScope(false))
        } else {
            Err(os_error("starting COM", hr))
        }
    }
}

impl Drop for ComScope {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: balances the successful CoInitializeEx of `enter`.
            unsafe { CoUninitialize() };
        }
    }
}

pub fn toggle_show_desktop() -> Result<()> {
    let _com = ComScope::enter()?;
    // SAFETY: creates the shell automation object and calls one method on it.
    unsafe {
        let shell: IShellDispatch4 = CoCreateInstance(&Shell, None, CLSCTX_ALL)
            .map_err(|e| os_error("opening the shell", e))?;
        shell
            .ToggleDesktop()
            .map_err(|e| os_error("toggling the desktop", e))
    }
}

/// The volume interface of the default capture device.
fn capture_endpoint() -> Result<IAudioEndpointVolume> {
    // SAFETY: standard Core Audio calls; every interface is released on drop.
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .map_err(|e| os_error("opening Core Audio", e))?;
        let device = enumerator
            .GetDefaultAudioEndpoint(eCapture, eConsole)
            .map_err(|e| {
                // ERROR_NOT_FOUND: no capture device is set up
                if e.code().0 as u32 == 0x8007_0490 {
                    PlatformError::NoDevice
                } else {
                    os_error("finding the microphone", e)
                }
            })?;
        device
            .Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None)
            .map_err(|e| os_error("opening the microphone", e))
    }
}

pub fn mic_muted() -> Result<bool> {
    let _com = ComScope::enter()?;
    let endpoint = capture_endpoint()?;
    // SAFETY: the interface is valid for the call.
    unsafe { endpoint.GetMute() }
        .map(|m| m.as_bool())
        .map_err(|e| os_error("reading the mute state", e))
}

pub fn set_mic_muted(muted: bool) -> Result<()> {
    let _com = ComScope::enter()?;
    let endpoint = capture_endpoint()?;
    // SAFETY: the interface is valid; a null event context is allowed.
    unsafe { endpoint.SetMute(muted, std::ptr::null()) }
        .map_err(|e| os_error("changing the mute state", e))
}

fn system_dir() -> Result<PathBuf> {
    std::env::var_os("SystemRoot")
        .map(|root| PathBuf::from(root).join("System32"))
        .ok_or_else(|| PlatformError::Os("the system folder is unknown".into()))
}

pub fn set_projection(mode: ProjectionMode) -> Result<()> {
    let (exe, args) = projection::command(mode, &system_dir()?);
    std::process::Command::new(&exe)
        .args(&args)
        .spawn()
        .map(|_| ())
        .map_err(|e| os_error("starting the display switch", e))
}

/// The display mode in use. A read of the display configuration database
/// (`QueryDisplayConfig` with `QDC_DATABASE_CURRENT`); nothing is changed.
pub fn projection_mode() -> Result<ProjectionMode> {
    use windows::Win32::Devices::Display::{
        GetDisplayConfigBufferSizes, QueryDisplayConfig, DISPLAYCONFIG_MODE_INFO,
        DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_TOPOLOGY_ID, QDC_DATABASE_CURRENT,
    };
    let (mut paths, mut modes) = (0u32, 0u32);
    // SAFETY: out pointers to local counters.
    unsafe { GetDisplayConfigBufferSizes(QDC_DATABASE_CURRENT, &mut paths, &mut modes) }
        .ok()
        .map_err(|e| os_error("reading the display configuration size", e))?;
    let mut path_info = vec![DISPLAYCONFIG_PATH_INFO::default(); paths.max(1) as usize];
    let mut mode_info = vec![DISPLAYCONFIG_MODE_INFO::default(); modes.max(1) as usize];
    let mut topology = DISPLAYCONFIG_TOPOLOGY_ID(0);
    // SAFETY: the arrays have the sizes the counters say.
    unsafe {
        QueryDisplayConfig(
            QDC_DATABASE_CURRENT,
            &mut paths,
            path_info.as_mut_ptr(),
            &mut modes,
            mode_info.as_mut_ptr(),
            Some(&mut topology),
        )
    }
    .ok()
    .map_err(|e| os_error("reading the display configuration", e))?;
    projection::from_topology(topology.0 as u32)
        .ok_or_else(|| PlatformError::Os(format!("unknown display topology {}", topology.0)))
}

pub fn open_screen_recorder() -> Result<()> {
    // SAFETY: both strings are static wide strings.
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            RECORDER_TARGET,
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    // values above 32 mean success
    if result.0 as usize > 32 {
        Ok(())
    } else {
        Err(PlatformError::Os(
            "the screen recording tool could not be opened".into(),
        ))
    }
}

fn local_stamp() -> Stamp {
    // SAFETY: reads the clock only.
    let t = unsafe { GetLocalTime() };
    Stamp {
        year: i32::from(t.wYear),
        month: u32::from(t.wMonth),
        day: u32::from(t.wDay),
        hour: u32::from(t.wHour),
        minute: u32::from(t.wMinute),
        second: u32::from(t.wSecond),
    }
}

/// Copies `area` of the screen as top-down 32 bit pixels.
fn grab(area: PxRect) -> Result<(u32, u32, Vec<u8>)> {
    let (w, h) = (area.width(), area.height());
    if w <= 0 || h <= 0 {
        return Err(PlatformError::Os("the display has no size".into()));
    }
    // SAFETY: every handle created here is released before returning.
    unsafe {
        let screen = GetDC(None);
        if screen.is_invalid() {
            return Err(PlatformError::Os("the screen could not be read".into()));
        }
        let memory = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, w, h);
        let previous = SelectObject(memory, bitmap.into());
        let copied = BitBlt(
            memory,
            0,
            0,
            w,
            h,
            Some(screen),
            area.left,
            area.top,
            SRCCOPY | CAPTUREBLT,
        );
        let mut pixels = vec![0u8; w as usize * h as usize * 4];
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                // a negative height asks for top-down rows
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let lines = if copied.is_ok() {
            GetDIBits(
                memory,
                bitmap,
                0,
                h as u32,
                Some(pixels.as_mut_ptr().cast()),
                &mut info,
                DIB_RGB_COLORS,
            )
        } else {
            0
        };
        SelectObject(memory, previous);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
        if lines != h {
            return Err(PlatformError::Os("the screen could not be copied".into()));
        }
        Ok((w as u32, h as u32, pixels))
    }
}

pub fn screenshot(area: PxRect, dir: &Path) -> Result<PathBuf> {
    let (w, h, pixels) = grab(area)?;
    let png = encode_png_bgra(w, h, &pixels).map_err(|e| os_error("encoding the image", e))?;
    std::fs::create_dir_all(dir).map_err(|e| os_error("creating the folder", e))?;
    let path = unique_path(dir, local_stamp(), Path::exists);
    std::fs::write(&path, png).map_err(|e| os_error("saving the image", e))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Creates the shell object that holds the desktop toggle, without
    /// calling it: calling it would minimize the user's windows.
    #[test]
    fn shell_object_with_the_desktop_toggle_can_be_created() {
        let _com = ComScope::enter().unwrap();
        // SAFETY: creates the object and drops it.
        let shell: windows::core::Result<IShellDispatch4> =
            unsafe { CoCreateInstance(&Shell, None, CLSCTX_ALL) };
        assert!(shell.is_ok(), "{:?}", shell.err());
    }

    /// The display switch program exists where the command builder points;
    /// it is not started.
    #[test]
    fn display_switch_program_exists() {
        let (exe, args) = projection::command(ProjectionMode::Extend, &system_dir().unwrap());
        assert!(exe.is_file(), "{}", exe.display());
        assert_eq!(args, ["/extend"]);
    }

    #[test]
    fn microphone_state_is_readable_or_absent() {
        match mic_muted() {
            Ok(_) | Err(PlatformError::NoDevice) => {}
            Err(e) => panic!("unexpected error: {e}"),
        }
    }

    #[test]
    fn local_time_is_plausible() {
        let s = local_stamp();
        assert!(s.year >= 2024 && (1..=12).contains(&s.month) && (1..=31).contains(&s.day));
        assert!(s.hour < 24 && s.minute < 60 && s.second < 61);
    }
}
