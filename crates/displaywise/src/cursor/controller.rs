//! The thread that joins the cursor window, the engine and the platform.

use super::engine::Engine;
use super::{CursorInfo, CursorSettings};
use displaywise_platform::cursor_host::{CursorEvent, CursorHost};
use displaywise_platform::cursor_lock::LockInput;
use displaywise_platform::hotkey;
use displaywise_platform::windows_cursor::ClipGuard;
use displaywise_platform::Platform;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Poll step while the shake detector runs.
const SHAKE_POLL: Duration = Duration::from_millis(16);
/// Poll step otherwise; commands and events wake the thread earlier.
const IDLE_POLL: Duration = Duration::from_millis(50);

enum Command {
    Toggle,
    Apply(CursorSettings),
    /// Releases the lock as if the session changed; for tests of the paths.
    #[cfg_attr(not(test), allow(dead_code))]
    Input(LockInput),
    Stop,
}

struct Inner {
    commands: Sender<Command>,
    info: Arc<Mutex<CursorInfo>>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl Drop for Inner {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Stop);
        if let Some(thread) = self.thread.lock().ok().and_then(|mut t| t.take()) {
            let _ = thread.join();
        }
    }
}

/// Handle of the cursor tools thread. Cloning gives another handle to the
/// same tools; the thread ends with the last handle and releases the lock.
#[derive(Clone)]
pub struct CursorHandle(Arc<Inner>);

impl CursorHandle {
    /// Starts the thread. `on_change` runs after the shown state changed, for
    /// example to repaint the tray; it must not block.
    pub fn spawn(
        platform: Arc<dyn Platform>,
        settings: CursorSettings,
        on_change: impl Fn() + Send + 'static,
    ) -> CursorHandle {
        let (commands, receiver) = channel();
        let info = Arc::new(Mutex::new(CursorInfo::default()));
        let thread_info = Arc::clone(&info);
        let thread = std::thread::Builder::new()
            .name("displaywise-cursor".to_owned())
            .spawn(move || run(receiver, platform, settings, thread_info, on_change))
            .map_err(|e| eprintln!("cursor thread not started: {e}"))
            .ok();
        CursorHandle(Arc::new(Inner {
            commands,
            info,
            thread: Mutex::new(thread),
        }))
    }

    /// Locks the display under the cursor, or releases the lock.
    pub fn toggle(&self) {
        let _ = self.0.commands.send(Command::Toggle);
    }

    /// Gives the tools new settings.
    pub fn apply(&self, settings: CursorSettings) {
        let _ = self.0.commands.send(Command::Apply(settings));
    }

    /// Sends one input to the lock, as the session or display messages do.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn input(&self, input: LockInput) {
        let _ = self.0.commands.send(Command::Input(input));
    }

    /// The current state.
    pub fn info(&self) -> CursorInfo {
        self.0.info.lock().map(|i| i.clone()).unwrap_or_default()
    }
}

fn publish(engine: &Engine, hotkey_status: &str, info: &Mutex<CursorInfo>, on_change: &impl Fn()) {
    let now = CursorInfo {
        lock_enabled: engine.settings().lock_enabled,
        locked_display: engine.state().display().map(str::to_owned),
        hotkey_status: hotkey_status.to_owned(),
        lock_error: engine.error().to_owned(),
        highlights: engine.highlights(),
    };
    let changed = match info.lock() {
        Ok(mut shown) => {
            let changed = shown.locked_display != now.locked_display
                || shown.lock_enabled != now.lock_enabled
                || shown.hotkey_status != now.hotkey_status
                || shown.lock_error != now.lock_error;
            *shown = now;
            changed
        }
        Err(_) => false,
    };
    if changed {
        on_change();
    }
}

fn apply_hotkey(
    host: Option<&CursorHost>,
    settings: &CursorSettings,
    applied: &mut Option<(bool, String)>,
    status: &mut String,
) {
    let wanted = (settings.lock_enabled, settings.hotkey.clone());
    if applied.as_ref() == Some(&wanted) {
        return;
    }
    *applied = Some(wanted);
    status.clear();
    let Some(host) = host else {
        return;
    };
    if !settings.lock_enabled || settings.hotkey.trim().is_empty() {
        // turned off, or cleared on purpose in the settings: no hotkey and no problem
        host.set_hotkey(None);
        return;
    }
    match hotkey::parse(&settings.hotkey) {
        Ok(h) => host.set_hotkey(Some(h)),
        Err(e) => {
            host.set_hotkey(None);
            *status = format!("Lock hotkey not set: {e}");
            eprintln!("{status}");
        }
    }
}

fn run(
    commands: Receiver<Command>,
    platform: Arc<dyn Platform>,
    settings: CursorSettings,
    info: Arc<Mutex<CursorInfo>>,
    on_change: impl Fn(),
) {
    // whatever ends this thread, the clip goes with it
    let _guard = ClipGuard::new();
    let (host, events) = match CursorHost::start() {
        Ok((host, events)) => (Some(host), Some(events)),
        Err(e) => {
            eprintln!("cursor tools: no window for hotkey and session changes: {e}");
            (None, None)
        }
    };
    let mut engine = Engine::new(platform, settings);
    let mut hotkey_applied = None;
    let mut hotkey_status = String::new();
    apply_hotkey(
        host.as_ref(),
        engine.settings(),
        &mut hotkey_applied,
        &mut hotkey_status,
    );
    let clock = Instant::now();
    loop {
        let wait = if engine.settings().shake_enabled {
            SHAKE_POLL
        } else {
            IDLE_POLL
        };
        match commands.recv_timeout(wait) {
            Ok(Command::Stop) | Err(RecvTimeoutError::Disconnected) => break,
            Ok(Command::Toggle) => engine.toggle(),
            Ok(Command::Input(LockInput::DisplayChange)) => engine.display_changed(),
            Ok(Command::Input(input)) => engine.input(input),
            Ok(Command::Apply(settings)) => {
                engine.apply_settings(settings);
                apply_hotkey(
                    host.as_ref(),
                    engine.settings(),
                    &mut hotkey_applied,
                    &mut hotkey_status,
                );
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
        if let Some(events) = &events {
            while let Ok(event) = events.try_recv() {
                match event {
                    CursorEvent::Hotkey => engine.toggle(),
                    CursorEvent::SessionLocked => engine.input(LockInput::SessionLocked),
                    CursorEvent::SessionUnlocked => engine.input(LockInput::SessionUnlocked),
                    CursorEvent::DisplayChange => engine.display_changed(),
                    CursorEvent::HotkeyRegistered => hotkey_status.clear(),
                    CursorEvent::HotkeyFailed(why) => {
                        eprintln!("{why}");
                        hotkey_status = why;
                    }
                }
            }
        }
        engine.poll(clock.elapsed().as_millis() as u64);
        publish(&engine, &hotkey_status, &info, &on_change);
    }
    engine.release();
    publish(&engine, &hotkey_status, &info, &on_change);
}
