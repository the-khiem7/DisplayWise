//! Identify displays (Windows): the number badges of the drag panel on every
//! display at once for [`IDENTIFY_MS`], so a person can match the numbers of
//! the settings to the screens. The badges are the click-through overlay
//! surfaces of the window switcher, drawn by the same renderer; they run on a
//! short-lived thread of their own.

use crate::overlay::{draw_badge, pump_messages, Surface};
use crate::panel_render;
use crate::switcher_panel::{badge_rect, DisplayArea};
use crate::theme::{Preferences, Theme};
use crate::windows_theme::WindowsValues;
use crate::{PlatformError, Result};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// How long the badges show.
pub const IDENTIFY_MS: u64 = 3000;

static SHOWING: AtomicBool = AtomicBool::new(false);

/// Shows a badge with `number` on each display and returns at once. A
/// second call while the badges show does nothing.
pub fn show(areas: Vec<DisplayArea>) -> Result<()> {
    if areas.is_empty() {
        return Err(PlatformError::Os("no display found".into()));
    }
    if SHOWING.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    std::thread::Builder::new()
        .name("displaywise-identify".to_owned())
        .spawn(move || {
            run(&areas);
            SHOWING.store(false, Ordering::SeqCst);
        })
        .map(|_| ())
        .map_err(|e| {
            SHOWING.store(false, Ordering::SeqCst);
            PlatformError::Os(format!("identify thread not started: {e}"))
        })
}

fn run(areas: &[DisplayArea]) {
    let theme =
        panel_render::Theme::for_theme(&Theme::resolve(Preferences::default(), &WindowsValues));
    let mut surfaces = Vec::new();
    for area in areas {
        let Ok(s) = Surface::new("DisplayWise identify") else {
            continue;
        };
        if let Err(e) = draw_badge(&s, badge_rect(area), area.number, false, area.dpi, &theme) {
            eprintln!("identify badge not drawn: {e}");
            continue;
        }
        s.show();
        surfaces.push(s);
    }
    let end = Instant::now() + Duration::from_millis(IDENTIFY_MS);
    while Instant::now() < end {
        pump_messages();
        std::thread::sleep(Duration::from_millis(16));
    }
    drop(surfaces);
    pump_messages();
}
