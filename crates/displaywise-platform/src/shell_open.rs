//! Opens a settings page of the operating system by its address. The caller
//! passes the address as one value; it is never joined into a shell string.

use crate::{PlatformError, Result};

/// Address of the Windows multitasking settings page, where the snap options live.
pub const MULTITASKING_URI: &str = "ms-settings:multitasking";

/// Something that can open an address with the system's default handler.
pub trait UriOpener {
    /// Opens the address, or says why it could not.
    fn open(&self, uri: &str) -> Result<()>;
}

/// Opens addresses through the shell (`ShellExecuteW` with the `open` verb).
pub struct ShellOpener;

impl UriOpener for ShellOpener {
    fn open(&self, uri: &str) -> Result<()> {
        open_with_shell(uri)
    }
}

/// Opens the Windows multitasking settings page. Only reads and shows a page;
/// it changes no setting.
pub fn open_multitasking_settings(opener: &dyn UriOpener) -> Result<()> {
    opener.open(MULTITASKING_URI)
}

#[cfg(windows)]
fn open_with_shell(uri: &str) -> Result<()> {
    use windows::core::{w, PCWSTR};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let wide: Vec<u16> = uri.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: the address is a null terminated wide string that lives through the call.
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(wide.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    // values above 32 mean success
    if result.0 as usize > 32 {
        Ok(())
    } else {
        Err(PlatformError::Os(format!(
            "the page could not be opened (code {})",
            result.0 as usize
        )))
    }
}

#[cfg(not(windows))]
fn open_with_shell(_uri: &str) -> Result<()> {
    Err(PlatformError::Unsupported)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct Fake {
        opened: RefCell<Vec<String>>,
        fail: bool,
    }

    impl UriOpener for Fake {
        fn open(&self, uri: &str) -> Result<()> {
            self.opened.borrow_mut().push(uri.to_owned());
            if self.fail {
                Err(PlatformError::Os("no handler".into()))
            } else {
                Ok(())
            }
        }
    }

    #[test]
    fn the_address_is_the_multitasking_page() {
        assert_eq!(MULTITASKING_URI, "ms-settings:multitasking");
        assert!(MULTITASKING_URI.starts_with("ms-settings:"));
        assert!(!MULTITASKING_URI.contains(' '));
    }

    #[test]
    fn the_opener_gets_exactly_the_address() {
        let fake = Fake {
            opened: RefCell::new(Vec::new()),
            fail: false,
        };
        open_multitasking_settings(&fake).unwrap();
        assert_eq!(*fake.opened.borrow(), vec!["ms-settings:multitasking"]);
    }

    #[test]
    fn a_failure_is_reported_to_the_caller() {
        let fake = Fake {
            opened: RefCell::new(Vec::new()),
            fail: true,
        };
        let err = open_multitasking_settings(&fake).unwrap_err();
        assert!(err.to_string().contains("no handler"));
    }
}
