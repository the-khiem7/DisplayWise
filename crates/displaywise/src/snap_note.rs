//! Text of the note about the Windows snap layouts bar in the settings window.

/// Label of the button that opens the Windows multitasking settings.
pub const OPEN_BUTTON: &str = "Open Windows multitasking settings";

/// Explains why two panels can show during a drag and how to turn the Windows one off.
pub const SNAP_NOTE: &str = "Windows can show its own snap layouts bar at the top of the screen as soon as you start to drag a window. That is a Windows feature. DisplayWise leaves it alone and never changes that setting, so both panels can show. To turn the Windows one off, open Settings > System > Multitasking > Snap windows and switch off \"Show snap layouts when I drag a window to the top of my screen\".";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_note_says_what_appears_who_owns_it_and_where_to_turn_it_off() {
        assert!(SNAP_NOTE.contains("snap layouts bar"));
        assert!(SNAP_NOTE.contains("Windows feature"));
        assert!(SNAP_NOTE.contains("leaves it alone"));
        assert!(SNAP_NOTE.contains("Settings > System > Multitasking > Snap windows"));
    }

    #[test]
    fn the_button_names_the_page_it_opens() {
        assert!(OPEN_BUTTON.contains("multitasking"));
        assert!(OPEN_BUTTON.len() < 48);
    }
}
