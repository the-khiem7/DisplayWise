//! Cursor clip calls (Windows).
//!
//! The clip is state of the whole desktop session, not of a window. Three
//! things make sure this process never leaves one behind: [`ClipGuard`]
//! releases on drop, [`install_panic_release`] releases when any thread
//! panics, and [`release_if_held`] is the one call every other path uses.

use crate::geometry::PxRect;
use crate::{PlatformError, Result};
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::Foundation::RECT;
use windows::Win32::UI::WindowsAndMessaging::{
    ClipCursor, GetClipCursor, GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN,
    SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
};

/// True while this process holds a clip.
static HELD: AtomicBool = AtomicBool::new(false);

fn os_error(what: &str, e: impl std::fmt::Display) -> PlatformError {
    PlatformError::Os(format!("{what} failed: {e}"))
}

fn to_rect(r: PxRect) -> RECT {
    RECT {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    }
}

/// Holds the cursor inside `rect`, or removes the hold with `None`.
pub fn set_clip(rect: Option<PxRect>) -> Result<()> {
    match rect {
        Some(r) => {
            let native = to_rect(r);
            // SAFETY: the pointer is valid for the call.
            unsafe { ClipCursor(Some(&native)) }.map_err(|e| os_error("ClipCursor", e))?;
            HELD.store(true, Ordering::SeqCst);
            Ok(())
        }
        None => {
            // SAFETY: a null rectangle removes the clip.
            let result = unsafe { ClipCursor(None) }.map_err(|e| os_error("ClipCursor", e));
            if result.is_ok() {
                HELD.store(false, Ordering::SeqCst);
            }
            result
        }
    }
}

/// True while this process holds a clip.
pub fn is_held() -> bool {
    HELD.load(Ordering::SeqCst)
}

/// Removes the clip when this process holds one; true when it did.
/// Never touches a clip set by another process.
pub fn release_if_held() -> bool {
    if HELD.swap(false, Ordering::SeqCst) {
        // SAFETY: a null rectangle removes the clip.
        let _ = unsafe { ClipCursor(None) };
        true
    } else {
        false
    }
}

/// The rectangle the cursor is held in. Without a clip the system reports the
/// whole virtual desktop.
pub fn clip() -> Result<PxRect> {
    let mut r = RECT::default();
    // SAFETY: the out pointer is valid for the call.
    unsafe { GetClipCursor(&mut r) }.map_err(|e| os_error("GetClipCursor", e))?;
    Ok(PxRect {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    })
}

/// The bounding rectangle of all displays.
pub fn virtual_desktop() -> Result<PxRect> {
    // SAFETY: plain metric reads.
    let (x, y, w, h) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };
    if w <= 0 || h <= 0 {
        return Err(PlatformError::Os("the virtual desktop has no size".into()));
    }
    Ok(PxRect {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    })
}

/// Releases the clip when dropped, if this process still holds one.
#[derive(Debug, Default)]
pub struct ClipGuard;

impl ClipGuard {
    /// A guard for the lifetime of the value.
    pub fn new() -> ClipGuard {
        ClipGuard
    }
}

impl Drop for ClipGuard {
    fn drop(&mut self) {
        release_if_held();
    }
}

/// Makes every panic release the clip before the previous hook runs.
pub fn install_panic_release() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        release_if_held();
        previous(info);
    }));
}
