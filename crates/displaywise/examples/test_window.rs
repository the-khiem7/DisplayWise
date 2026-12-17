//! A tiny application for the app group end-to-end tests: it opens one
//! titled window and keeps it until the window is closed.
//!
//! Arguments (all optional):
//! - `--title <text>`: window title (default `DisplayWise test window`);
//! - `--no-window`: run without a window (to test the wait for a window);
//! - `--lifetime <seconds>`: the process ends by itself after this time
//!   (default 120), so a forgotten test cannot leave it running.

#[cfg(windows)]
fn main() {
    imp::run();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("test_window runs on Windows only");
}

#[cfg(windows)]
mod imp {
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::Graphics::Gdi::HBRUSH;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::HiDpi::{
        SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, KillTimer, PostQuitMessage,
        RegisterClassExW, SetTimer, ShowWindow, TranslateMessage, CW_USEDEFAULT, MSG,
        SW_SHOWNOACTIVATE, WM_DESTROY, WM_TIMER, WNDCLASSEXW, WS_OVERLAPPEDWINDOW,
    };

    const LIFETIME_TIMER: usize = 1;
    /// System colour index of window backgrounds.
    const COLOR_WINDOW: i32 = 5;

    unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        match m {
            WM_DESTROY => {
                // SAFETY: ends this thread's message loop.
                unsafe { PostQuitMessage(0) };
                LRESULT(0)
            }
            WM_TIMER if w.0 == LIFETIME_TIMER => {
                // SAFETY: stops the timer and the loop of this process.
                unsafe {
                    let _ = KillTimer(Some(h), LIFETIME_TIMER);
                    PostQuitMessage(0);
                }
                LRESULT(0)
            }
            // SAFETY: default handling of every other message.
            _ => unsafe { DefWindowProcW(h, m, w, l) },
        }
    }

    pub fn run() {
        let mut title = "DisplayWise test window".to_owned();
        let mut with_window = true;
        let mut lifetime_secs = 120u32;
        let mut args = std::env::args().skip(1);
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--title" => title = args.next().unwrap_or(title),
                "--no-window" => with_window = false,
                "--lifetime" => {
                    lifetime_secs = args
                        .next()
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(lifetime_secs)
                }
                _ => {}
            }
        }
        if !with_window {
            std::thread::sleep(std::time::Duration::from_secs(u64::from(
                lifetime_secs.min(8),
            )));
            return;
        }
        // SAFETY: plain Win32 calls on objects created here; the window is
        // owned by this process and lives until the loop ends.
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let instance = GetModuleHandleW(None).expect("module handle");
            let class = w!("DisplayWiseGroupTestWindow");
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(proc),
                hInstance: instance.into(),
                lpszClassName: class,
                hbrBackground: HBRUSH((COLOR_WINDOW + 1) as usize as *mut _),
                ..Default::default()
            };
            RegisterClassExW(&wc);
            let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
            let hwnd = CreateWindowExW(
                Default::default(),
                class,
                PCWSTR(wide.as_ptr()),
                WS_OVERLAPPEDWINDOW,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                480,
                320,
                None,
                None,
                Some(instance.into()),
                None,
            )
            .expect("window");
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            SetTimer(
                Some(hwnd),
                LIFETIME_TIMER,
                lifetime_secs.saturating_mul(1000),
                None,
            );
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}
