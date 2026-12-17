use crate::geometry::PxRect;
use crate::{DisplayInfo, DragEvent, DragWatch, Platform, PlatformError, Result, WindowId};
use std::sync::mpsc::Receiver;

/// Placeholder for systems without a real implementation yet.
pub struct StubPlatform;

impl Platform for StubPlatform {
    fn init_process(&self) -> Result<()> {
        Ok(())
    }

    fn displays(&self) -> Result<Vec<DisplayInfo>> {
        Ok(Vec::new())
    }

    fn autostart_enabled(&self) -> Result<bool> {
        Ok(false)
    }

    fn set_autostart(&self, _enabled: bool) -> Result<()> {
        Err(PlatformError::Unsupported)
    }

    fn watch_window_drags(&self) -> Result<(DragWatch, Receiver<DragEvent>)> {
        Err(PlatformError::Unsupported)
    }

    fn cursor_position(&self) -> Result<(i32, i32)> {
        Err(PlatformError::Unsupported)
    }

    fn window_rect(&self, _window: WindowId) -> Result<PxRect> {
        Err(PlatformError::Unsupported)
    }

    fn is_maximized(&self, _window: WindowId) -> Result<bool> {
        Err(PlatformError::Unsupported)
    }

    fn place_window(&self, _window: WindowId, _target: PxRect) -> Result<()> {
        Err(PlatformError::Unsupported)
    }

    fn maximize_window(&self, _window: WindowId) -> Result<()> {
        Err(PlatformError::Unsupported)
    }

    fn top_level_windows(&self, _with_args: bool) -> Result<Vec<crate::WindowInfo>> {
        Err(PlatformError::Unsupported)
    }

    fn launch(&self, _exe: &std::path::Path, _args: &[String]) -> Result<u32> {
        Err(PlatformError::Unsupported)
    }
}
