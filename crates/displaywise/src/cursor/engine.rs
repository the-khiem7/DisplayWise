//! The logic of the cursor tools over the platform trait. No window code and
//! no thread, so it is tested with a fake platform.

use super::CursorSettings;
use displaywise_platform::cursor_lock::{
    clip_rect, display_at, CursorLock, LockAction, LockInput, LockState,
};
use displaywise_platform::shake::{ShakeConfig, ShakeDetector};
use displaywise_platform::{DisplayInfo, Platform};
use std::sync::Arc;

/// How long the display list is trusted between display change messages.
const DISPLAY_REFRESH_MS: u64 = 2000;

/// Lock state machine, shake detector and the platform calls between them.
pub struct Engine {
    platform: Arc<dyn Platform>,
    settings: CursorSettings,
    lock: CursorLock,
    detector: ShakeDetector,
    displays: Vec<DisplayInfo>,
    displays_read_at: Option<u64>,
    error: String,
    highlights: u32,
}

impl Engine {
    /// An engine with the cursor free.
    pub fn new(platform: Arc<dyn Platform>, settings: CursorSettings) -> Engine {
        let detector =
            ShakeDetector::new(ShakeConfig::from_sensitivity(settings.shake_sensitivity));
        Engine {
            platform,
            settings,
            lock: CursorLock::new(),
            detector,
            displays: Vec::new(),
            displays_read_at: None,
            error: String::new(),
            highlights: 0,
        }
    }

    /// The settings in use.
    pub fn settings(&self) -> &CursorSettings {
        &self.settings
    }

    /// The lock state.
    pub fn state(&self) -> &LockState {
        self.lock.state()
    }

    /// The last problem with the lock; empty when fine.
    pub fn error(&self) -> &str {
        &self.error
    }

    /// Number of rings shown.
    pub fn highlights(&self) -> u32 {
        self.highlights
    }

    fn refresh_displays(&mut self, now_ms: u64) {
        match self.platform.displays() {
            Ok(list) => {
                self.displays = list;
                self.displays_read_at = Some(now_ms);
            }
            Err(e) => eprintln!("cursor tools: {e}"),
        }
    }

    /// Takes new settings. Turning the lock off releases it.
    pub fn apply_settings(&mut self, settings: CursorSettings) {
        if settings.shake_sensitivity != self.settings.shake_sensitivity {
            self.detector
                .set_config(ShakeConfig::from_sensitivity(settings.shake_sensitivity));
        }
        let lock_turned_off = !settings.lock_enabled;
        self.settings = settings;
        if lock_turned_off {
            self.input(LockInput::Release);
            self.error.clear();
        }
    }

    /// Locks the display under the cursor, or releases the lock.
    pub fn toggle(&mut self) {
        if !self.settings.lock_enabled {
            self.error = "The cursor lock is turned off in the settings".to_owned();
            return;
        }
        self.refresh_displays(0);
        let cursor = match self.platform.cursor_position() {
            Ok(p) => p,
            Err(_) => self
                .displays
                .iter()
                .find(|d| d.primary)
                .map_or((0, 0), |d| (d.x, d.y)),
        };
        self.input(LockInput::Toggle { cursor });
    }

    /// Releases the lock when it is on. Called on exit and when the session changes.
    pub fn release(&mut self) {
        self.input(LockInput::Release);
    }

    /// The display configuration changed: look the displays up again and let
    /// the lock follow its display.
    pub fn display_changed(&mut self) {
        self.refresh_displays(0);
        self.input(LockInput::DisplayChange);
    }

    /// Applies an input to the lock and carries out what it asks for.
    pub fn input(&mut self, input: LockInput) {
        if self.displays.is_empty() && !matches!(input, LockInput::Release) {
            self.refresh_displays(0);
        }
        match self.lock.apply(input, &self.displays) {
            LockAction::None => {
                if matches!(input, LockInput::Toggle { .. }) {
                    self.error = "No display found".to_owned();
                }
            }
            LockAction::Clip(rect) => match self.platform.set_cursor_clip(Some(rect)) {
                Ok(()) => self.error.clear(),
                Err(e) => {
                    self.error = format!("Could not lock the cursor: {e}");
                    // the lock is not on: do not claim it
                    self.lock.apply(LockInput::Release, &self.displays);
                    let _ = self.platform.set_cursor_clip(None);
                }
            },
            LockAction::Release => match self.platform.set_cursor_clip(None) {
                Ok(()) => self.error.clear(),
                Err(e) => self.error = format!("Could not release the cursor: {e}"),
            },
        }
    }

    /// One poll of the cursor position for the shake detector. `now_ms` is a
    /// clock that only grows. True when a ring was shown.
    pub fn poll(&mut self, now_ms: u64) -> bool {
        if !self.settings.shake_enabled {
            return false;
        }
        if self
            .displays_read_at
            .is_none_or(|at| now_ms.saturating_sub(at) >= DISPLAY_REFRESH_MS)
        {
            self.refresh_displays(now_ms);
        }
        let Ok((x, y)) = self.platform.cursor_position() else {
            return false;
        };
        let Some(display) = display_at(&self.displays, x, y) else {
            return false;
        };
        let (area, dpi) = (clip_rect(display), display.dpi);
        if !self.detector.feed(now_ms, x, y, dpi) {
            return false;
        }
        match self.platform.show_cursor_highlight((x, y), area, dpi) {
            Ok(()) => {
                self.highlights += 1;
                true
            }
            Err(e) => {
                eprintln!("cursor highlight: {e}");
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use displaywise_platform::geometry::PxRect;
    use displaywise_platform::{DragEvent, DragWatch, PlatformError, Result, WindowId, WindowInfo};
    use std::path::{Path, PathBuf};
    use std::sync::mpsc::Receiver;
    use std::sync::Mutex;

    /// Centre, display rectangle and DPI of a ring.
    type Ring = ((i32, i32), PxRect, u32);

    #[derive(Default)]
    struct Fake {
        displays: Mutex<Vec<DisplayInfo>>,
        cursor: Mutex<(i32, i32)>,
        clip: Mutex<Option<PxRect>>,
        clip_calls: Mutex<Vec<Option<PxRect>>>,
        rings: Mutex<Vec<Ring>>,
        fail_clip: Mutex<bool>,
    }

    fn display(name: &str, x: i32, y: i32, w: u32, h: u32, dpi: u32) -> DisplayInfo {
        DisplayInfo {
            name: name.to_owned(),
            x,
            y,
            width: w,
            height: h,
            primary: x == 0 && y == 0,
            work: PxRect::from_size(x, y, w, h),
            dpi,
        }
    }

    impl Fake {
        fn two_displays() -> Arc<Fake> {
            let f = Fake::default();
            *f.displays.lock().unwrap() = vec![
                display("D1", 0, 0, 1920, 1080, 96),
                display("D2", 1920, 0, 2560, 1440, 192),
            ];
            Arc::new(f)
        }
        fn at(&self, x: i32, y: i32) {
            *self.cursor.lock().unwrap() = (x, y);
        }
        fn clip(&self) -> Option<PxRect> {
            *self.clip.lock().unwrap()
        }
    }

    impl Platform for Fake {
        fn init_process(&self) -> Result<()> {
            Ok(())
        }
        fn displays(&self) -> Result<Vec<DisplayInfo>> {
            Ok(self.displays.lock().unwrap().clone())
        }
        fn autostart_enabled(&self) -> Result<bool> {
            Ok(false)
        }
        fn set_autostart(&self, _: bool) -> Result<()> {
            Err(PlatformError::Unsupported)
        }
        fn watch_window_drags(&self) -> Result<(DragWatch, Receiver<DragEvent>)> {
            Err(PlatformError::Unsupported)
        }
        fn cursor_position(&self) -> Result<(i32, i32)> {
            Ok(*self.cursor.lock().unwrap())
        }
        fn window_rect(&self, _: WindowId) -> Result<PxRect> {
            Err(PlatformError::Unsupported)
        }
        fn is_maximized(&self, _: WindowId) -> Result<bool> {
            Err(PlatformError::Unsupported)
        }
        fn place_window(&self, _: WindowId, _: PxRect) -> Result<()> {
            Err(PlatformError::Unsupported)
        }
        fn maximize_window(&self, _: WindowId) -> Result<()> {
            Err(PlatformError::Unsupported)
        }
        fn top_level_windows(&self, _: bool) -> Result<Vec<WindowInfo>> {
            Ok(Vec::new())
        }
        fn launch(&self, _: &Path, _: &[String]) -> Result<u32> {
            Err(PlatformError::Unsupported)
        }
        fn toggle_show_desktop(&self) -> Result<()> {
            Ok(())
        }
        fn mic_muted(&self) -> Result<bool> {
            Err(PlatformError::NoDevice)
        }
        fn set_mic_muted(&self, _: bool) -> Result<()> {
            Err(PlatformError::NoDevice)
        }
        fn set_projection(&self, _: displaywise_platform::ProjectionMode) -> Result<()> {
            Ok(())
        }
        fn screenshot(&self, _: PxRect, _: &Path) -> Result<PathBuf> {
            Err(PlatformError::Unsupported)
        }
        fn open_screen_recorder(&self) -> Result<()> {
            Ok(())
        }
        fn set_cursor_clip(&self, rect: Option<PxRect>) -> Result<()> {
            self.clip_calls.lock().unwrap().push(rect);
            if rect.is_some() && *self.fail_clip.lock().unwrap() {
                return Err(PlatformError::Os("refused".into()));
            }
            *self.clip.lock().unwrap() = rect;
            Ok(())
        }
        fn show_cursor_highlight(
            &self,
            center: (i32, i32),
            display: PxRect,
            dpi: u32,
        ) -> Result<()> {
            self.rings.lock().unwrap().push((center, display, dpi));
            Ok(())
        }
    }

    fn settings() -> CursorSettings {
        CursorSettings {
            lock_enabled: true,
            hotkey: "Ctrl+Alt+L".to_owned(),
            shake_enabled: true,
            shake_sensitivity: 5,
        }
    }

    fn engine(fake: &Arc<Fake>) -> Engine {
        Engine::new(fake.clone(), settings())
    }

    #[test]
    fn toggle_clips_the_display_under_the_cursor_and_releases_on_the_second_toggle() {
        let fake = Fake::two_displays();
        let mut e = engine(&fake);
        fake.at(3000, 700);
        e.toggle();
        assert_eq!(e.state().display(), Some("D2"));
        assert_eq!(fake.clip(), Some(PxRect::from_size(1920, 0, 2560, 1440)));
        e.toggle();
        assert!(!e.state().is_locked());
        assert_eq!(fake.clip(), None);
        assert!(e.error().is_empty());
    }

    #[test]
    fn a_session_change_releases_the_clip() {
        for input in [LockInput::SessionLocked, LockInput::SessionUnlocked] {
            let fake = Fake::two_displays();
            let mut e = engine(&fake);
            fake.at(10, 10);
            e.toggle();
            assert!(fake.clip().is_some());
            e.input(input);
            assert_eq!(fake.clip(), None);
            assert!(!e.state().is_locked());
        }
    }

    #[test]
    fn a_display_change_reclips_the_same_display() {
        let fake = Fake::two_displays();
        let mut e = engine(&fake);
        fake.at(3000, 700);
        e.toggle();
        *fake.displays.lock().unwrap() = vec![
            display("D1", 0, 0, 1920, 1080, 96),
            display("D2", 1920, 0, 1920, 1080, 96),
        ];
        e.display_changed();
        assert_eq!(fake.clip(), Some(PxRect::from_size(1920, 0, 1920, 1080)));
        assert_eq!(e.state().display(), Some("D2"));
    }

    #[test]
    fn a_display_change_that_removes_the_display_releases() {
        let fake = Fake::two_displays();
        let mut e = engine(&fake);
        fake.at(3000, 700);
        e.toggle();
        *fake.displays.lock().unwrap() = vec![display("D1", 0, 0, 1920, 1080, 96)];
        e.display_changed();
        assert_eq!(fake.clip(), None);
        assert!(!e.state().is_locked());
    }

    #[test]
    fn turning_the_lock_off_releases_and_blocks_toggles() {
        let fake = Fake::two_displays();
        let mut e = engine(&fake);
        fake.at(10, 10);
        e.toggle();
        let mut off = settings();
        off.lock_enabled = false;
        e.apply_settings(off);
        assert_eq!(fake.clip(), None);
        e.toggle();
        assert_eq!(fake.clip(), None);
        assert!(!e.state().is_locked());
        assert!(e.error().contains("turned off"));
    }

    #[test]
    fn a_refused_clip_leaves_the_lock_off_and_reports() {
        let fake = Fake::two_displays();
        *fake.fail_clip.lock().unwrap() = true;
        let mut e = engine(&fake);
        fake.at(10, 10);
        e.toggle();
        assert!(!e.state().is_locked());
        assert!(e.error().contains("Could not lock"));
        assert_eq!(fake.clip(), None);
    }

    #[test]
    fn release_without_a_lock_is_harmless() {
        let fake = Fake::two_displays();
        let mut e = engine(&fake);
        e.release();
        assert!(fake.clip_calls.lock().unwrap().is_empty());
    }

    #[test]
    fn no_displays_means_an_error_and_no_clip() {
        let fake = Arc::new(Fake::default());
        let mut e = engine(&fake);
        e.toggle();
        assert!(!e.state().is_locked());
        assert_eq!(e.error(), "No display found");
        assert!(fake.clip_calls.lock().unwrap().is_empty());
    }

    fn shake(e: &mut Engine, fake: &Fake, from_ms: u64, centre: (i32, i32), amplitude: f64) -> u32 {
        let before = e.highlights();
        for step in 0..60u64 {
            let t = from_ms + step * 16;
            let phase = ((step as f64) * 16.0 / 1000.0 * 6.0).fract();
            let v = if phase < 0.5 {
                phase * 4.0 - 1.0
            } else {
                3.0 - phase * 4.0
            };
            fake.at(centre.0 + (v * amplitude) as i32, centre.1);
            e.poll(t);
        }
        e.highlights() - before
    }

    #[test]
    fn a_shake_shows_one_ring_on_the_display_of_the_cursor() {
        let fake = Fake::two_displays();
        let mut e = engine(&fake);
        assert_eq!(shake(&mut e, &fake, 0, (500, 500), 90.0), 1);
        let rings = fake.rings.lock().unwrap().clone();
        assert_eq!(rings.len(), 1);
        assert_eq!(rings[0].1, PxRect::from_size(0, 0, 1920, 1080));
        assert_eq!(rings[0].2, 96);
    }

    #[test]
    fn the_ring_goes_to_the_other_display_with_its_scale() {
        let fake = Fake::two_displays();
        let mut e = engine(&fake);
        // at 200 percent the swing must be twice as long
        assert_eq!(shake(&mut e, &fake, 0, (3200, 700), 60.0), 0);
        assert_eq!(shake(&mut e, &fake, 5000, (3200, 700), 190.0), 1);
        let rings = fake.rings.lock().unwrap().clone();
        assert_eq!(rings.len(), 1);
        assert_eq!(rings[0].1, PxRect::from_size(1920, 0, 2560, 1440));
        assert_eq!(rings[0].2, 192);
    }

    #[test]
    fn shake_off_shows_nothing() {
        let fake = Fake::two_displays();
        let mut e = engine(&fake);
        let mut s = settings();
        s.shake_enabled = false;
        e.apply_settings(s);
        assert_eq!(shake(&mut e, &fake, 0, (500, 500), 90.0), 0);
    }

    #[test]
    fn a_second_shake_in_the_cooldown_shows_no_second_ring() {
        let fake = Fake::two_displays();
        let mut e = engine(&fake);
        assert_eq!(shake(&mut e, &fake, 0, (500, 500), 90.0), 1);
        assert_eq!(shake(&mut e, &fake, 960, (500, 500), 90.0), 0);
    }

    #[test]
    fn sensitivity_changes_reach_the_detector() {
        let fake = Fake::two_displays();
        let mut e = engine(&fake);
        let mut s = settings();
        s.shake_sensitivity = 1;
        e.apply_settings(s);
        // swings of 100 px are enough at 5 (needs 84) but not at 1 (needs 120)
        assert_eq!(shake(&mut e, &fake, 0, (500, 500), 50.0), 0);
        e.apply_settings(settings());
        assert_eq!(shake(&mut e, &fake, 5000, (500, 500), 50.0), 1);
    }
}
