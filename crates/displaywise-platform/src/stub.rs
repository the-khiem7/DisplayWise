use crate::{DisplayInfo, Platform, PlatformError, Result};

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
}
