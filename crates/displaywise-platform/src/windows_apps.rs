//! Windows: listing open application windows, starting a program and
//! maximizing a window.

use crate::apps::{is_console_class, WindowInfo};
use crate::cmdline::{build_command_line, split_command_line};
use crate::drag::{is_trackable, WindowId};
use crate::geometry::PxRect;
use crate::windows_drag::{visible_frame, window_facts};
use crate::{PlatformError, Result};
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use windows::core::{BOOL, PCWSTR, PWSTR};
use windows::Wdk::System::Threading::{NtQueryInformationProcess, ProcessBasicInformation};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ELEVATION_REQUIRED, HANDLE, HWND, LPARAM, RECT, TRUE,
};
use windows::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows::Win32::System::Threading::{
    CreateProcessW, GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, PEB,
    PROCESS_BASIC_INFORMATION, PROCESS_CREATION_FLAGS, PROCESS_INFORMATION, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_READ, RTL_USER_PROCESS_PARAMETERS, STARTUPINFOW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindow, GetWindowRect, GetWindowTextLengthW, GetWindowTextW,
    GetWindowThreadProcessId, IsIconic, IsWindow, IsZoomed, ShowWindow, GW_OWNER, SW_MAXIMIZE,
};

fn hwnd(id: WindowId) -> HWND {
    HWND(id as *mut c_void)
}

/// Closes a process handle when dropped.
struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        // SAFETY: the handle was returned by OpenProcess and is closed once.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

fn open_process(
    pid: u32,
    access: windows::Win32::System::Threading::PROCESS_ACCESS_RIGHTS,
) -> Option<OwnedHandle> {
    // SAFETY: plain call; failure (access denied, process gone) gives None.
    unsafe { OpenProcess(access, false, pid) }
        .ok()
        .map(OwnedHandle)
}

/// Full path of the executable of a process.
fn exe_path_of(pid: u32) -> Option<PathBuf> {
    let process = open_process(pid, PROCESS_QUERY_LIMITED_INFORMATION)?;
    let mut buf = vec![0u16; 1024];
    let mut len = buf.len() as u32;
    // SAFETY: the buffer and its length describe the same allocation.
    unsafe {
        QueryFullProcessImageNameW(
            process.0,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
    }
    .ok()?;
    Some(PathBuf::from(String::from_utf16_lossy(
        &buf[..len as usize],
    )))
}

/// Reads one value of type `T` from another process.
///
/// # Safety
/// `T` must be a plain-data type for which any bit pattern is valid.
unsafe fn read_remote<T: Default>(process: HANDLE, address: *const c_void) -> Option<T> {
    let mut value = T::default();
    let mut read = 0usize;
    // SAFETY: the destination is a local `T` of exactly the size passed.
    unsafe {
        ReadProcessMemory(
            process,
            address,
            &mut value as *mut T as *mut c_void,
            std::mem::size_of::<T>(),
            Some(&mut read),
        )
    }
    .ok()?;
    (read == std::mem::size_of::<T>()).then_some(value)
}

/// Command line arguments of a process, read from its process environment
/// block. `None` when the process cannot be read (other user, elevated,
/// protected) or its layout is not the native one.
fn args_of(pid: u32) -> Option<Vec<String>> {
    use windows::Win32::System::Threading::PROCESS_QUERY_INFORMATION;
    let process = open_process(pid, PROCESS_QUERY_INFORMATION | PROCESS_VM_READ)?;
    let mut info = PROCESS_BASIC_INFORMATION::default();
    let mut returned = 0u32;
    // SAFETY: `info` is a valid buffer of the size passed.
    let status = unsafe {
        NtQueryInformationProcess(
            process.0,
            ProcessBasicInformation,
            &mut info as *mut _ as *mut c_void,
            std::mem::size_of::<PROCESS_BASIC_INFORMATION>() as u32,
            &mut returned,
        )
    };
    if status.0 != 0 || info.PebBaseAddress.is_null() {
        return None;
    }
    // SAFETY: both structures are plain data; reads fail instead of faulting.
    let params = unsafe {
        let peb: PEB = read_remote(process.0, info.PebBaseAddress as *const c_void)?;
        if peb.ProcessParameters.is_null() {
            return None;
        }
        let params: RTL_USER_PROCESS_PARAMETERS =
            read_remote(process.0, peb.ProcessParameters as *const c_void)?;
        params
    };
    let command = params.CommandLine;
    let units = (command.Length / 2) as usize;
    if units == 0 || command.Buffer.is_null() || units > 32_768 {
        return None;
    }
    let mut text = vec![0u16; units];
    let mut read = 0usize;
    // SAFETY: the destination holds `units` u16 values.
    unsafe {
        ReadProcessMemory(
            process.0,
            command.Buffer.0 as *const c_void,
            text.as_mut_ptr() as *mut c_void,
            units * 2,
            Some(&mut read),
        )
    }
    .ok()?;
    if read != units * 2 {
        return None;
    }
    Some(split_command_line(&String::from_utf16_lossy(&text)).1)
}

fn title_of(h: HWND) -> String {
    // SAFETY: read-only queries on a handle into a buffer of the length passed.
    unsafe {
        let len = GetWindowTextLengthW(h).max(0) as usize;
        if len == 0 {
            return String::new();
        }
        let mut buf = vec![0u16; len + 1];
        let got = GetWindowTextW(h, &mut buf).max(0) as usize;
        String::from_utf16_lossy(&buf[..got])
    }
}

struct Collector {
    list: Vec<WindowInfo>,
    with_args: bool,
}

unsafe extern "system" fn collect(h: HWND, data: LPARAM) -> BOOL {
    // SAFETY: `data` is the address of the Collector passed by `top_level_windows`.
    let state = unsafe { &mut *(data.0 as *mut Collector) };
    let list = &mut state.list;
    let id = h.0 as WindowId;
    // SAFETY: read-only queries on a handle.
    unsafe {
        let facts = window_facts(id);
        if !is_trackable(&facts) || IsIconic(h).as_bool() || is_console_class(&facts.class) {
            return TRUE;
        }
        if GetWindow(h, GW_OWNER).is_ok_and(|owner| !owner.0.is_null()) {
            return TRUE;
        }
        let title = title_of(h);
        if title.is_empty() {
            return TRUE;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if pid == 0 || pid == GetCurrentProcessId() {
            return TRUE;
        }
        let frame = match visible_frame(id) {
            Some(f) => f,
            None => {
                let mut r = RECT::default();
                if GetWindowRect(h, &mut r).is_err() {
                    return TRUE;
                }
                PxRect {
                    left: r.left,
                    top: r.top,
                    right: r.right,
                    bottom: r.bottom,
                }
            }
        };
        if frame.width() <= 0 || frame.height() <= 0 {
            return TRUE;
        }
        list.push(WindowInfo {
            id,
            pid,
            title,
            exe_path: exe_path_of(pid),
            args: if state.with_args { args_of(pid) } else { None },
            frame,
            maximized: IsZoomed(h).as_bool(),
        });
    }
    TRUE
}

/// Lists visible, normal, non-minimized top-level windows of other processes,
/// topmost first. Only metadata is read; no window is touched. Reading the
/// command lines costs a few memory reads per process, so it is optional.
pub fn top_level_windows(with_args: bool) -> Result<Vec<WindowInfo>> {
    let mut state = Collector {
        list: Vec::new(),
        with_args,
    };
    // SAFETY: the callback only runs during this call and `list` outlives it.
    unsafe { EnumWindows(Some(collect), LPARAM(&mut state as *mut Collector as isize)) }
        .map_err(|e| PlatformError::Os(format!("EnumWindows failed: {e}")))?;
    Ok(state.list)
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Starts a program without elevation and without a shell. The executable is
/// passed as the application name and the arguments are quoted into the
/// command line with the argument rules, so they stay data. Returns the
/// process id.
pub fn launch(exe: &Path, args: &[String]) -> Result<u32> {
    if !exe.is_file() {
        return Err(PlatformError::Os("the executable was not found".into()));
    }
    let exe_text = exe.to_string_lossy();
    if exe_text.contains('\0') || args.iter().any(|a| a.contains('\0')) {
        return Err(PlatformError::Os("invalid character in the command".into()));
    }
    let app = wide(&exe_text);
    let mut command = wide(&build_command_line(&exe_text, args));
    let dir = exe.parent().map(|p| wide(&p.to_string_lossy()));
    let startup = STARTUPINFOW {
        cb: std::mem::size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let mut process = PROCESS_INFORMATION::default();
    // SAFETY: all strings are NUL terminated and outlive the call; the command
    // line buffer is writable as the API requires.
    let result = unsafe {
        CreateProcessW(
            PCWSTR(app.as_ptr()),
            Some(PWSTR(command.as_mut_ptr())),
            None,
            None,
            false,
            PROCESS_CREATION_FLAGS(0),
            None,
            dir.as_ref().map_or(PCWSTR::null(), |d| PCWSTR(d.as_ptr())),
            &startup,
            &mut process,
        )
    };
    match result {
        Ok(()) => {
            // SAFETY: both handles were just returned by CreateProcessW.
            unsafe {
                let _ = CloseHandle(process.hThread);
                let _ = CloseHandle(process.hProcess);
            }
            Ok(process.dwProcessId)
        }
        Err(e) if e.code() == ERROR_ELEVATION_REQUIRED.to_hresult() => Err(PlatformError::Os(
            "the program needs administrator rights".into(),
        )),
        Err(e) => Err(PlatformError::Os(format!(
            "could not start the program: {e}"
        ))),
    }
}

/// Maximizes a window.
pub fn maximize(id: WindowId) -> Result<()> {
    let h = hwnd(id);
    // SAFETY: a handle check followed by a show command.
    unsafe {
        if !IsWindow(Some(h)).as_bool() {
            return Err(PlatformError::Os("the window no longer exists".into()));
        }
        let _ = ShowWindow(h, SW_MAXIMIZE);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listing_reads_metadata_and_skips_own_windows() {
        let list = top_level_windows(true).expect("windows can be listed");
        let own = unsafe { GetCurrentProcessId() };
        for w in &list {
            assert_ne!(w.pid, own);
            assert!(!w.title.is_empty());
            assert!(w.frame.width() > 0 && w.frame.height() > 0);
        }
    }

    #[test]
    fn launching_a_missing_program_fails_cleanly() {
        let missing = std::env::temp_dir().join("dw-no-such-program.exe");
        assert!(launch(&missing, &[]).is_err());
    }

    #[test]
    fn maximizing_a_missing_window_fails() {
        assert!(maximize(0x7fff_ff01).is_err());
    }
}
