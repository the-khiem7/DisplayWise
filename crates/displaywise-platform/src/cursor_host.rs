//! The hidden window that listens for the things that end or change a cursor
//! lock (Windows): the lock hotkey, locking and unlocking of the session, and
//! a change of the display configuration.
//!
//! The window is a hidden top-level window, not a message-only one, because
//! only top-level windows receive the display change broadcast. It runs on its
//! own thread, which also owns the hotkey registration.

use crate::hotkey::Hotkey;
use crate::{PlatformError, Result};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::RemoteDesktop::{
    WTSRegisterSessionNotification, WTSUnRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION,
};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
    GetWindowLongPtrW, PeekMessageW, PostThreadMessageW, RegisterClassW, SetWindowLongPtrW,
    TranslateMessage, CREATESTRUCTW, GWLP_USERDATA, MSG, PM_NOREMOVE, WM_APP, WM_DISPLAYCHANGE,
    WM_HOTKEY, WM_NCCREATE, WNDCLASSW, WS_EX_TOOLWINDOW, WS_POPUP,
};

/// `WM_WTSSESSION_CHANGE`.
const WM_WTSSESSION_CHANGE: u32 = 0x02B1;
/// `WTS_SESSION_LOCK`.
const WTS_SESSION_LOCK: usize = 0x7;
/// `WTS_SESSION_UNLOCK`.
const WTS_SESSION_UNLOCK: usize = 0x8;
const HOTKEY_ID: i32 = 1;
const MOD_NOREPEAT: u32 = 0x4000;

/// What the window reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CursorEvent {
    /// The lock hotkey was pressed.
    Hotkey,
    /// The session was locked.
    SessionLocked,
    /// The session was unlocked.
    SessionUnlocked,
    /// The display configuration changed.
    DisplayChange,
    /// The hotkey is registered.
    HotkeyRegistered,
    /// The hotkey could not be registered; the text says why.
    HotkeyFailed(String),
}

enum Cmd {
    SetHotkey(Option<Hotkey>),
    Stop,
}

/// Handle of the window thread. Dropping it closes the window and the thread.
pub struct CursorHost {
    thread_id: Arc<AtomicU32>,
    commands: Sender<Cmd>,
    thread: Option<JoinHandle<()>>,
}

impl CursorHost {
    /// Starts the window thread.
    pub fn start() -> Result<(CursorHost, Receiver<CursorEvent>)> {
        let thread_id = Arc::new(AtomicU32::new(0));
        let (commands, command_rx) = channel();
        let (events, event_rx) = channel();
        let (ready_tx, ready_rx) = channel();
        let shared = Arc::clone(&thread_id);
        let thread = std::thread::Builder::new()
            .name("displaywise-cursor-host".to_owned())
            .spawn(move || thread_main(command_rx, events, shared, ready_tx))
            .map_err(|e| PlatformError::Os(format!("cursor thread not started: {e}")))?;
        match ready_rx.recv() {
            Ok(Ok(())) => Ok((
                CursorHost {
                    thread_id,
                    commands,
                    thread: Some(thread),
                },
                event_rx,
            )),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(e)
            }
            Err(_) => Err(PlatformError::Os("cursor thread ended at start".into())),
        }
    }

    fn send(&self, cmd: Cmd) {
        if self.commands.send(cmd).is_ok() {
            let id = self.thread_id.load(Ordering::SeqCst);
            if id != 0 {
                // SAFETY: posts a thread message to the window thread.
                let _ = unsafe { PostThreadMessageW(id, WM_APP, WPARAM(0), LPARAM(0)) };
            }
        }
    }

    /// Registers the global lock hotkey, or removes it with `None`.
    pub fn set_hotkey(&self, hotkey: Option<Hotkey>) {
        self.send(Cmd::SetHotkey(hotkey));
    }
}

impl Drop for CursorHost {
    fn drop(&mut self) {
        self.send(Cmd::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_NCCREATE {
        let create = &*(lparam.0 as *const CREATESTRUCTW);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, create.lpCreateParams as isize);
        return DefWindowProcW(hwnd, message, wparam, lparam);
    }
    let sender = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Sender<CursorEvent>;
    if !sender.is_null() {
        let sender = &*sender;
        match message {
            WM_DISPLAYCHANGE => {
                let _ = sender.send(CursorEvent::DisplayChange);
            }
            WM_WTSSESSION_CHANGE => match wparam.0 {
                WTS_SESSION_LOCK => {
                    let _ = sender.send(CursorEvent::SessionLocked);
                }
                WTS_SESSION_UNLOCK => {
                    let _ = sender.send(CursorEvent::SessionUnlocked);
                }
                _ => {}
            },
            _ => {}
        }
    }
    DefWindowProcW(hwnd, message, wparam, lparam)
}

fn thread_main(
    commands: Receiver<Cmd>,
    events: Sender<CursorEvent>,
    shared: Arc<AtomicU32>,
    ready: Sender<Result<()>>,
) {
    // SAFETY: registers a class, creates a hidden window and runs the message
    // loop of this thread; everything is released before the thread ends.
    unsafe {
        let hinstance = GetModuleHandleW(None).unwrap_or_default();
        let class = w!("DisplayWiseCursorHost");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: hinstance.into(),
            lpszClassName: class,
            ..Default::default()
        };
        // a second registration fails harmlessly
        RegisterClassW(&wc);
        let mut probe = MSG::default();
        let _ = PeekMessageW(&mut probe, None, 0, 0, PM_NOREMOVE);
        let events_ptr: *const Sender<CursorEvent> = &events;
        let hwnd = match CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class,
            w!("DisplayWise cursor host"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(hinstance.into()),
            Some(events_ptr as *const std::ffi::c_void),
        ) {
            Ok(h) => h,
            Err(e) => {
                let _ = ready.send(Err(PlatformError::Os(format!(
                    "CreateWindowEx failed: {e}"
                ))));
                return;
            }
        };
        let session = WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION).is_ok();
        if !session {
            eprintln!("cursor lock: session changes are not reported");
        }
        shared.store(GetCurrentThreadId(), Ordering::SeqCst);
        let _ = ready.send(Ok(()));

        let mut hotkey_registered = false;
        let mut msg = MSG::default();
        'run: while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            match msg.message {
                WM_APP => {
                    while let Ok(cmd) = commands.try_recv() {
                        match cmd {
                            Cmd::Stop => break 'run,
                            Cmd::SetHotkey(hotkey) => {
                                if hotkey_registered {
                                    let _ = UnregisterHotKey(None, HOTKEY_ID);
                                    hotkey_registered = false;
                                }
                                if let Some(h) = hotkey {
                                    let mods = HOT_KEY_MODIFIERS(h.modifiers() | MOD_NOREPEAT);
                                    match RegisterHotKey(None, HOTKEY_ID, mods, h.vk) {
                                        Ok(()) => {
                                            hotkey_registered = true;
                                            let _ = events.send(CursorEvent::HotkeyRegistered);
                                        }
                                        Err(e) => {
                                            let _ =
                                                events.send(CursorEvent::HotkeyFailed(format!(
                                                    "{} is taken by another program ({e})",
                                                    h.canonical()
                                                )));
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                WM_HOTKEY => {
                    let _ = events.send(CursorEvent::Hotkey);
                }
                _ => {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
        if hotkey_registered {
            let _ = UnregisterHotKey(None, HOTKEY_ID);
        }
        if session {
            let _ = WTSUnRegisterSessionNotification(hwnd);
        }
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        let _ = DestroyWindow(hwnd);
    }
}
