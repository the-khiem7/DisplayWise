//! Window switcher: while a window is dragged, a small panel next to it offers eight
//! layouts and, with several displays, a button per display; a number badge shows on
//! every display. Dropping on a layout box places the window there.
//!
//! The panel and the badges belong to a dedicated thread that pumps its own messages, so
//! the settings window never has to be open or repainting for the switcher to
//! work.

#[cfg(windows)]
mod controller;
#[cfg(all(test, windows))]
mod e2e;

use std::sync::mpsc::Sender;
use std::thread::JoinHandle;

/// What the switcher is asked to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SwitcherSettings {
    /// Show the panel while a window is dragged.
    pub enabled: bool,
    /// `appearance.theme`: the drag panel is light, dark or follows Windows.
    pub mode: displaywise_platform::theme::AppMode,
}

enum Command {
    Settings(SwitcherSettings),
    Stop,
}

/// Handle of the switcher thread. Dropping it stops the thread.
pub struct SwitcherHandle {
    commands: Sender<Command>,
    thread: Option<JoinHandle<()>>,
}

impl SwitcherHandle {
    /// Starts the switcher thread with the given settings.
    pub fn spawn(settings: SwitcherSettings) -> Self {
        let (commands, receiver) = std::sync::mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("displaywise-switcher".to_owned())
            .spawn(move || run(receiver, settings))
            .map_err(|e| eprintln!("switcher thread not started: {e}"))
            .ok();
        Self { commands, thread }
    }

    /// Applies new settings; takes effect within a tenth of a second.
    pub fn apply(&self, settings: SwitcherSettings) {
        let _ = self.commands.send(Command::Settings(settings));
    }
}

impl Drop for SwitcherHandle {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(windows)]
fn run(commands: std::sync::mpsc::Receiver<Command>, settings: SwitcherSettings) {
    use std::sync::mpsc::RecvTimeoutError;
    use std::time::Duration;

    const IDLE_WAIT: Duration = Duration::from_millis(100);
    const BUSY_WAIT: Duration = Duration::from_millis(16);

    let mut controller = controller::Controller::new(displaywise_platform::current(), settings);
    let mut watch = None;
    let mut watch_failed = false;
    loop {
        while let Ok(command) = commands.try_recv() {
            match command {
                Command::Stop => return,
                Command::Settings(s) => {
                    controller.set_settings(s);
                    watch_failed = false;
                }
            }
        }
        if controller.settings().enabled {
            if watch.is_none() && !watch_failed {
                match controller.platform().watch_window_drags() {
                    Ok(w) => watch = Some(w),
                    Err(e) => {
                        eprintln!("window switcher unavailable: {e}");
                        watch_failed = true;
                    }
                }
            }
        } else {
            watch = None;
        }
        let wait = if controller.is_busy() {
            BUSY_WAIT
        } else {
            IDLE_WAIT
        };
        let mut lost = false;
        match &watch {
            Some((_, events)) => match events.recv_timeout(wait) {
                Ok(event) => {
                    controller.on_drag(event);
                    while let Ok(event) = events.try_recv() {
                        controller.on_drag(event);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => lost = true,
            },
            None => std::thread::sleep(wait),
        }
        if lost {
            watch = None;
            watch_failed = true;
        }
        controller.tick();
    }
}

#[cfg(not(windows))]
fn run(commands: std::sync::mpsc::Receiver<Command>, _settings: SwitcherSettings) {
    while let Ok(command) = commands.recv() {
        if matches!(command, Command::Stop) {
            return;
        }
    }
}
