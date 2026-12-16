//! Operating system layer for DisplayWise.
//!
//! All OS specific calls live behind the [`Platform`] trait. Windows has a
//! real implementation; other systems get a stub so the workspace still builds.

use std::path::Path;

pub mod geometry;
pub mod targets;

#[cfg(windows)]
pub mod overlay;
#[cfg(windows)]
mod windows_impl;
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
