//! Cursor lock state machine and clip rectangle. No OS calls.
//!
//! The lock holds the cursor on one display. The display is remembered by its
//! device name, so a change of the display list moves nothing by accident:
//! the lock follows the display when it still exists and ends when it does not.

use crate::geometry::PxRect;
use crate::DisplayInfo;

/// Whether the cursor is held, and on which display.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum LockState {
    #[default]
    Unlocked,
    /// Locked to the display with this device name.
    Locked(String),
}

impl LockState {
    /// True while the cursor is held.
    pub fn is_locked(&self) -> bool {
        matches!(self, LockState::Locked(_))
    }

    /// Device name of the locked display.
    pub fn display(&self) -> Option<&str> {
        match self {
            LockState::Locked(name) => Some(name),
            LockState::Unlocked => None,
        }
    }
}

/// What can happen to the lock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockInput {
    /// The hotkey or a button; the cursor position decides the display.
    Toggle { cursor: (i32, i32) },
    /// The session was locked.
    SessionLocked,
    /// The session was unlocked.
    SessionUnlocked,
    /// The display configuration changed.
    DisplayChange,
    /// Release for any reason: switched off in the settings, the panel, exit.
    Release,
}

/// What the caller does with the system after an input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockAction {
    /// Nothing to do.
    None,
    /// Clip the cursor to this rectangle (physical pixels).
    Clip(PxRect),
    /// Remove the clip.
    Release,
}

/// The rectangle the cursor is held in: the full display, taskbar included
/// (DW-D12), so the taskbar and its tray stay reachable.
pub fn clip_rect(display: &DisplayInfo) -> PxRect {
    PxRect::from_size(display.x, display.y, display.width, display.height)
}

/// The display that holds the point, or the nearest one when the point is
/// outside every display. `None` when there are no displays.
pub fn display_at(displays: &[DisplayInfo], x: i32, y: i32) -> Option<&DisplayInfo> {
    if let Some(d) = displays.iter().find(|d| clip_rect(d).contains(x, y)) {
        return Some(d);
    }
    displays.iter().min_by_key(|d| {
        let r = clip_rect(d);
        let dx = (r.left - x).max(0).max(x - (r.right - 1)) as i64;
        let dy = (r.top - y).max(0).max(y - (r.bottom - 1)) as i64;
        dx * dx + dy * dy
    })
}

/// The lock state machine.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CursorLock {
    state: LockState,
}

impl CursorLock {
    /// A lock in the unlocked state.
    pub fn new() -> CursorLock {
        CursorLock::default()
    }

    /// The current state.
    pub fn state(&self) -> &LockState {
        &self.state
    }

    /// Applies an input and tells what to do with the system.
    pub fn apply(&mut self, input: LockInput, displays: &[DisplayInfo]) -> LockAction {
        match (&self.state, input) {
            (LockState::Unlocked, LockInput::Toggle { cursor }) => {
                match display_at(displays, cursor.0, cursor.1) {
                    Some(d) => {
                        self.state = LockState::Locked(d.name.clone());
                        LockAction::Clip(clip_rect(d))
                    }
                    None => LockAction::None,
                }
            }
            (LockState::Locked(_), LockInput::Toggle { .. })
            | (
                LockState::Locked(_),
                LockInput::SessionLocked | LockInput::SessionUnlocked | LockInput::Release,
            ) => {
                self.state = LockState::Unlocked;
                LockAction::Release
            }
            (LockState::Locked(name), LockInput::DisplayChange) => {
                match displays.iter().find(|d| &d.name == name) {
                    Some(d) => LockAction::Clip(clip_rect(d)),
                    None => {
                        self.state = LockState::Unlocked;
                        LockAction::Release
                    }
                }
            }
            (LockState::Unlocked, _) => LockAction::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn display(name: &str, x: i32, y: i32, w: u32, h: u32) -> DisplayInfo {
        DisplayInfo {
            name: name.to_owned(),
            x,
            y,
            width: w,
            height: h,
            primary: x == 0 && y == 0,
            work: PxRect::from_size(x, y, w, h - 40),
            dpi: 96,
        }
    }

    fn two() -> Vec<DisplayInfo> {
        vec![
            display("D1", 0, 0, 1920, 1080),
            display("D2", 1920, -200, 2560, 1440),
        ]
    }

    #[test]
    fn clip_is_the_full_display_not_the_work_area() {
        let d = display("D1", 0, 0, 1920, 1080);
        let r = clip_rect(&d);
        assert_eq!(r, PxRect::from_size(0, 0, 1920, 1080));
        assert_ne!(r, d.work);
    }

    #[test]
    fn toggle_locks_the_display_under_the_cursor() {
        let mut lock = CursorLock::new();
        let action = lock.apply(
            LockInput::Toggle {
                cursor: (2000, 100),
            },
            &two(),
        );
        assert_eq!(
            action,
            LockAction::Clip(PxRect::from_size(1920, -200, 2560, 1440))
        );
        assert_eq!(lock.state(), &LockState::Locked("D2".to_owned()));
    }

    #[test]
    fn toggle_twice_releases() {
        let mut lock = CursorLock::new();
        lock.apply(LockInput::Toggle { cursor: (10, 10) }, &two());
        let action = lock.apply(LockInput::Toggle { cursor: (10, 10) }, &two());
        assert_eq!(action, LockAction::Release);
        assert!(!lock.state().is_locked());
    }

    #[test]
    fn cursor_outside_every_display_picks_the_nearest() {
        let d = two();
        assert_eq!(display_at(&d, -50, 500).unwrap().name, "D1");
        assert_eq!(display_at(&d, 5000, 0).unwrap().name, "D2");
        assert_eq!(display_at(&d, 1000, 1300).unwrap().name, "D1");
    }

    #[test]
    fn no_display_means_no_lock() {
        let mut lock = CursorLock::new();
        assert_eq!(
            lock.apply(LockInput::Toggle { cursor: (0, 0) }, &[]),
            LockAction::None
        );
        assert!(!lock.state().is_locked());
    }

    #[test]
    fn session_lock_and_unlock_release() {
        for input in [LockInput::SessionLocked, LockInput::SessionUnlocked] {
            let mut lock = CursorLock::new();
            lock.apply(LockInput::Toggle { cursor: (10, 10) }, &two());
            assert_eq!(lock.apply(input, &two()), LockAction::Release);
            assert_eq!(lock.state(), &LockState::Unlocked);
        }
    }

    #[test]
    fn explicit_release_ends_the_lock() {
        let mut lock = CursorLock::new();
        lock.apply(LockInput::Toggle { cursor: (10, 10) }, &two());
        assert_eq!(lock.apply(LockInput::Release, &two()), LockAction::Release);
        assert_eq!(lock.apply(LockInput::Release, &two()), LockAction::None);
    }

    #[test]
    fn unlocked_ignores_everything_but_toggle() {
        let mut lock = CursorLock::new();
        for input in [
            LockInput::SessionLocked,
            LockInput::SessionUnlocked,
            LockInput::DisplayChange,
            LockInput::Release,
        ] {
            assert_eq!(lock.apply(input, &two()), LockAction::None);
        }
    }

    #[test]
    fn display_change_reclips_the_same_display_by_name() {
        let mut lock = CursorLock::new();
        lock.apply(
            LockInput::Toggle {
                cursor: (2000, 100),
            },
            &two(),
        );
        // the display moved and changed size, the name is the same
        let changed = vec![
            display("D1", 0, 0, 1920, 1080),
            display("D2", 1920, 0, 1920, 1080),
        ];
        assert_eq!(
            lock.apply(LockInput::DisplayChange, &changed),
            LockAction::Clip(PxRect::from_size(1920, 0, 1920, 1080))
        );
        assert_eq!(lock.state().display(), Some("D2"));
    }

    #[test]
    fn display_change_in_another_order_keeps_the_display() {
        let mut lock = CursorLock::new();
        lock.apply(
            LockInput::Toggle {
                cursor: (2000, 100),
            },
            &two(),
        );
        let mut reordered = two();
        reordered.reverse();
        assert!(matches!(
            lock.apply(LockInput::DisplayChange, &reordered),
            LockAction::Clip(r) if r == PxRect::from_size(1920, -200, 2560, 1440)
        ));
    }

    #[test]
    fn display_change_releases_when_the_display_is_gone() {
        let mut lock = CursorLock::new();
        lock.apply(
            LockInput::Toggle {
                cursor: (2000, 100),
            },
            &two(),
        );
        let only_first = vec![display("D1", 0, 0, 1920, 1080)];
        assert_eq!(
            lock.apply(LockInput::DisplayChange, &only_first),
            LockAction::Release
        );
        assert_eq!(lock.state(), &LockState::Unlocked);
    }
}
