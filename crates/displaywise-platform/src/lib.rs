//! Operating system layer for DisplayWise.
//!
//! All OS specific calls live behind the [`Platform`] trait. Windows has a
//! real implementation; other systems get a stub so the workspace still builds.

use std::path::Path;
use std::sync::mpsc::Receiver;

pub use apps::WindowInfo;
pub use drag::{DragEvent, DragWatch, WindowId};
use geometry::PxRect;
pub use projection::ProjectionMode;

pub mod apps;
pub mod capture;
pub mod cmdline;
pub mod contrast;
pub mod cursor_lock;
pub mod drag;
pub mod geometry;
pub mod hotkey;
pub mod icons;
pub mod panel_a11y;
pub mod panel_draw;
pub mod panel_focus;
pub mod panel_layout;
pub mod panel_motion;
pub mod panel_render;
pub mod projection;
pub mod raster;
pub mod shake;
pub mod shell_open;
pub mod switcher_panel;
pub mod theme;
pub mod toast;
pub mod toast_draw;
#[rustfmt::skip]
pub mod tokens;

#[cfg(windows)]
pub mod cursor_host;
#[cfg(windows)]
pub mod highlight;
#[cfg(windows)]
pub mod identify;
#[cfg(windows)]
pub mod overlay;
#[cfg(windows)]
pub mod panel_host;
#[cfg(windows)]
pub mod toast_host;
#[cfg(windows)]
mod windows_actions;
#[cfg(windows)]
mod windows_apps;
#[cfg(windows)]
pub mod windows_cursor;
#[cfg(windows)]
mod windows_drag;
#[cfg(windows)]
mod windows_impl;
#[cfg(windows)]
pub mod windows_menu;
#[cfg(windows)]
pub mod windows_theme;
#[cfg(windows)]
pub use windows_impl::WindowsPlatform;

#[cfg(not(windows))]
mod stub;
#[cfg(not(windows))]
pub use stub::StubPlatform;

/// Name of the autostart entry written for the application.
pub const AUTOSTART_NAME: &str = "DisplayWise";

/// Errors reported by the platform layer.
#[derive(Debug, thiserror::Error)]
pub enum PlatformError {
    /// The operation is not available on this operating system.
    #[error("operation not supported on this platform")]
    Unsupported,
    /// An operating system call failed.
    #[error("{0}")]
    Os(String),
    /// There is no device for the request, for example no microphone.
    #[error("no device found")]
    NoDevice,
}

/// Result type of the platform layer.
pub type Result<T> = std::result::Result<T, PlatformError>;

/// A connected display, in virtual desktop pixel coordinates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayInfo {
    /// Device name reported by the system.
    pub name: String,
    /// Left edge of the display.
    pub x: i32,
    /// Top edge of the display.
    pub y: i32,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// True for the primary display.
    pub primary: bool,
    /// Display minus taskbar and docked bars.
    pub work: PxRect,
    /// Effective DPI of the display (96 is 100 percent).
    pub dpi: u32,
}

impl DisplayInfo {
    /// The display as the switcher panel model sees it. `index` is the position
    /// in the display list and gives the number when the device name has none.
    pub fn panel_area(&self, index: usize) -> switcher_panel::DisplayArea {
        switcher_panel::DisplayArea {
            number: switcher_panel::display_number(&self.name).unwrap_or(index as u32 + 1),
            monitor: PxRect::from_size(self.x, self.y, self.width, self.height),
            work: self.work,
            dpi: self.dpi,
        }
    }
}
/// Operating system services used by the application.
pub trait Platform: Send + Sync {
    /// Prepares the process, for example per-monitor DPI awareness.
    /// Call once at startup before any window is created.
    fn init_process(&self) -> Result<()>;
    /// Lists the connected displays.
    fn displays(&self) -> Result<Vec<DisplayInfo>>;
    /// Reports whether the application starts with the user session.
    fn autostart_enabled(&self) -> Result<bool>;
    /// Turns start with the user session on or off.
    fn set_autostart(&self, enabled: bool) -> Result<()>;
    /// Starts reporting the start and end of window move/size loops for normal
    /// top-level windows. Dropping the returned handle stops the watcher.
    fn watch_window_drags(&self) -> Result<(DragWatch, Receiver<DragEvent>)>;
    /// Cursor position in physical pixels of the virtual desktop. A read only.
    fn cursor_position(&self) -> Result<(i32, i32)>;
    /// Rectangle of a window, including its invisible border.
    fn window_rect(&self, window: WindowId) -> Result<PxRect>;
    /// Visible frame of a window, without the invisible border the system adds.
    /// Falls back to the window rectangle when the system does not report it.
    fn window_frame(&self, window: WindowId) -> Result<PxRect> {
        self.window_rect(window)
    }
    /// Tells whether the window is maximized.
    fn is_maximized(&self, window: WindowId) -> Result<bool>;
    /// Restores the window when maximized and places it so its visible frame
    /// equals `target` (physical pixels).
    fn place_window(&self, window: WindowId, target: PxRect) -> Result<()>;
    /// Maximizes a window.
    fn maximize_window(&self, window: WindowId) -> Result<()>;
    /// Lists the visible, normal, non-minimized top-level windows of other
    /// processes with their executable, display rectangle and, when
    /// with_args is set and readable, command line arguments. Reads
    /// metadata only.
    fn top_level_windows(&self, with_args: bool) -> Result<Vec<WindowInfo>>;
    /// Starts a program without elevation and without a shell and returns its
    /// process id. The arguments are quoted, never interpreted.
    fn launch(&self, exe: &Path, args: &[String]) -> Result<u32>;
    /// Minimizes the windows of the desktop, or brings them back when they were minimized this way.
    /// Uses the shell, sends no key input.
    fn toggle_show_desktop(&self) -> Result<()>;
    /// True when the default microphone is muted. NoDevice when there is none.
    fn mic_muted(&self) -> Result<bool>;
    /// Mutes or unmutes the default microphone.
    fn set_mic_muted(&self, muted: bool) -> Result<()>;
    /// Opens the operating system display switch with the given mode. This changes how the displays are used.
    fn set_projection(&self, mode: ProjectionMode) -> Result<()>;
    /// The display mode in use, read from the display configuration. A read
    /// only: nothing is changed.
    fn projection_mode(&self) -> Result<ProjectionMode> {
        Err(PlatformError::Unsupported)
    }
    /// Saves the pixels of rea (physical pixels of the virtual desktop) as a PNG file in dir, creating dir when needed, and returns the file path. Nothing is copied to the clipboard.
    fn screenshot(&self, area: PxRect, dir: &Path) -> Result<std::path::PathBuf>;
    /// Opens the operating system screen recording tool. It cannot be stopped from here.
    fn open_screen_recorder(&self) -> Result<()>;
    /// Holds the cursor inside the rectangle (physical pixels), or removes the hold with None.
    /// The hold is system wide and belongs to this process; it ends with it.
    fn set_cursor_clip(&self, _rect: Option<PxRect>) -> Result<()> {
        Err(PlatformError::Unsupported)
    }
    /// The rectangle the cursor is held in. With no hold this is the whole virtual desktop.
    fn cursor_clip(&self) -> Result<PxRect> {
        Err(PlatformError::Unsupported)
    }
    /// The bounding rectangle of all displays.
    fn virtual_desktop(&self) -> Result<PxRect> {
        Err(PlatformError::Unsupported)
    }
    /// Starts the highlight ring around the center point on the given display (with its DPI).
    /// Returns at once; the ring removes itself after about 600 ms.
    fn show_cursor_highlight(
        &self,
        _center: (i32, i32),
        _display: PxRect,
        _dpi: u32,
    ) -> Result<()> {
        Err(PlatformError::Unsupported)
    }
    /// Shows a toast in the bottom right of the work area of the display
    /// under the cursor. It never takes the focus.
    fn show_toast(&self, _toast: toast::ToastSpec) -> Result<()> {
        Err(PlatformError::Unsupported)
    }
    /// Keeps the toasts above this rectangle (the open quick panel), or not.
    fn set_toast_avoid(&self, _rect: Option<PxRect>) {}
    /// Sets who hears about pressed toast action buttons.
    fn set_toast_handler(&self, _handler: toast::ToastHandler) {}
    /// Shows a number badge on each display for 3 seconds and returns at
    /// once. Each area carries the number to show.
    fn identify_displays(&self, _areas: &[switcher_panel::DisplayArea]) -> Result<()> {
        Err(PlatformError::Unsupported)
    }
}

/// Returns the implementation for the operating system this build targets.
pub fn current() -> Box<dyn Platform> {
    #[cfg(windows)]
    {
        Box::new(WindowsPlatform)
    }
    #[cfg(not(windows))]
    {
        Box::new(StubPlatform)
    }
}

/// Builds the command stored for autostart: the executable path in quotes.
pub fn autostart_command(exe: &Path) -> String {
    format!("\"{}\"", exe.display())
}

/// Tells whether a stored autostart command points at the given executable.
/// Windows paths are compared without regard to case.
pub fn autostart_matches(stored: &str, exe: &Path) -> bool {
    stored.trim().eq_ignore_ascii_case(&autostart_command(exe))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn command_is_quoted() {
        let exe = PathBuf::from("app dir").join("displaywise.exe");
        let cmd = autostart_command(&exe);
        assert!(cmd.starts_with('"') && cmd.ends_with('"'));
        assert!(cmd.contains("displaywise.exe"));
    }

    #[test]
    fn match_ignores_case_and_padding() {
        let exe = PathBuf::from("Tools").join("DisplayWise.exe");
        let stored = format!(" {} ", autostart_command(&exe).to_uppercase());
        assert!(autostart_matches(&stored, &exe));
    }

    #[test]
    fn match_rejects_other_executable() {
        let exe = PathBuf::from("a").join("displaywise.exe");
        let other = PathBuf::from("b").join("displaywise.exe");
        assert!(!autostart_matches(&autostart_command(&other), &exe));
    }
}
