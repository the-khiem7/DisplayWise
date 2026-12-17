//! Visibility of the settings window. The app lives in the tray, so the window
//! must be hidden at start and hidden again, not closed, when the user closes it.
//!
//! eframe shows the window itself after the first painted frame, whatever the
//! viewport builder asked for. The first frame therefore has to send a hide
//! command; it takes effect right after that frame is shown.

/// What the window should do in this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Leave the window as it is.
    None,
    /// Hide the window and keep running.
    Hide,
    /// Refuse the close request and hide the window.
    CancelCloseAndHide,
}

/// Decides the visibility commands frame by frame.
#[derive(Debug)]
pub struct WindowVisibility {
    first_frame: bool,
}

impl WindowVisibility {
    pub fn new() -> Self {
        Self { first_frame: true }
    }

    /// Called once per frame. A close request hides the window unless the app is
    /// quitting; the first frame hides the window that the framework just showed.
    pub fn frame(&mut self, close_requested: bool, quitting: bool) -> Action {
        let first = std::mem::take(&mut self.first_frame);
        if close_requested && !quitting {
            Action::CancelCloseAndHide
        } else if first {
            Action::Hide
        } else {
            Action::None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_frame_hides_once() {
        let mut v = WindowVisibility::new();
        assert_eq!(v.frame(false, false), Action::Hide);
        assert_eq!(v.frame(false, false), Action::None);
        assert_eq!(v.frame(false, false), Action::None);
    }

    #[test]
    fn close_request_hides_instead_of_closing() {
        let mut v = WindowVisibility::new();
        v.frame(false, false);
        assert_eq!(v.frame(true, false), Action::CancelCloseAndHide);
        assert_eq!(v.frame(false, false), Action::None);
    }

    #[test]
    fn close_while_quitting_is_left_alone() {
        let mut v = WindowVisibility::new();
        v.frame(false, false);
        assert_eq!(v.frame(true, true), Action::None);
    }

    #[test]
    fn close_on_the_first_frame_still_hides() {
        let mut v = WindowVisibility::new();
        assert_eq!(v.frame(true, false), Action::CancelCloseAndHide);
        assert_eq!(v.frame(false, false), Action::None);
    }
}
