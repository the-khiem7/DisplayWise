//! Drag overlay state machine. It reacts to drag events, shows one overlay per
//! display while a window is being moved, highlights the tile under the cursor
//! and places the window when the drag ends.
//!
//! Everything it reads from the system is a read: the cursor position and window
//! rectangles. It sends no input.

use super::SwitcherSettings;
use displaywise_platform::geometry::PxRect;
use displaywise_platform::overlay::{pump_messages, OverlayWindow};
use displaywise_platform::targets::{
    build_tiles, draw_rect, hit_test, MonitorArea, Tile, TileLayout,
};
use displaywise_platform::{DragEvent, Platform, WindowId};

/// Fully transparent colour of the overlay (0x00BBGGRR).
const COLOR_KEY: u32 = 0x00ff_00ff;
/// Fill of an idle tile.
pub(super) const COLOR_TILE: u32 = 0x0060_4830;
/// Fill of the target under the cursor (accent blue).
pub(super) const COLOR_HOT: u32 = 0x00ed_802f;
/// Overall overlay opacity.
const OVERLAY_ALPHA: u8 = 150;

/// What the controller is doing.
enum Phase {
    /// No drag, or a drag that is not a plain move.
    Idle,
    /// A move/size loop started; the overlay waits for proof that it is a move.
    /// `maximized`: the window was maximized at the start, so the system may
    /// restore it to its normal size once the drag begins.
    Pending {
        window: WindowId,
        start: PxRect,
        maximized: bool,
    },
    /// A move is under way and the overlays are up.
    Active(Session),
}

/// Overlays and tiles of one drag.
struct Session {
    window: WindowId,
    size: (i32, i32),
    areas: Vec<MonitorArea>,
    tiles: Vec<Tile>,
    overlays: Vec<OverlayWindow>,
    hot: Option<usize>,
}

/// Reacts to drags using a platform and settings.
pub struct Controller {
    platform: Box<dyn Platform>,
    settings: SwitcherSettings,
    phase: Phase,
}

fn size_of(r: PxRect) -> (i32, i32) {
    (r.width(), r.height())
}

impl Controller {
    pub fn new(platform: Box<dyn Platform>, settings: SwitcherSettings) -> Self {
        Self {
            platform,
            settings,
            phase: Phase::Idle,
        }
    }

    pub fn platform(&self) -> &dyn Platform {
        self.platform.as_ref()
    }

    pub fn settings(&self) -> SwitcherSettings {
        self.settings
    }

    /// True while a drag is being followed (the caller should poll quickly).
    pub fn is_busy(&self) -> bool {
        !matches!(self.phase, Phase::Idle)
    }

    /// True while the overlays are visible.
    pub fn is_active(&self) -> bool {
        matches!(self.phase, Phase::Active(_))
    }

    /// Applies new settings. A drag in progress is cancelled when the switcher
    /// is turned off; a changed layout takes effect from the next drag.
    pub fn set_settings(&mut self, settings: SwitcherSettings) {
        self.settings = settings;
        if !settings.enabled {
            self.cancel();
        }
    }

    /// Drops any drag in progress and hides the overlays.
    pub fn cancel(&mut self) {
        self.phase = Phase::Idle;
    }

    /// Handles the start or end of a window move/size loop.
    pub fn on_drag(&mut self, event: DragEvent) {
        if event.start {
            self.cancel();
            if !self.settings.enabled {
                return;
            }
            self.phase = match self.platform.window_rect(event.window) {
                Ok(start) => Phase::Pending {
                    window: event.window,
                    start,
                    maximized: self.platform.is_maximized(event.window).unwrap_or(false),
                },
                Err(_) => Phase::Idle,
            };
            return;
        }
        let phase = std::mem::replace(&mut self.phase, Phase::Idle);
        let Phase::Active(session) = phase else {
            return;
        };
        if session.window != event.window {
            self.phase = Phase::Active(session);
            return;
        }
        let target = self
            .platform
            .cursor_position()
            .ok()
            .and_then(|(x, y)| hit_test(&session.tiles, x, y))
            .map(|i| session.tiles[i].target);
        let window = session.window;
        // Hide the overlays before the window moves.
        drop(session);
        if let Some(target) = target {
            if let Err(e) = self.platform.place_window(window, target) {
                eprintln!("could not place window: {e}");
            }
        }
    }

    /// Follows the drag: confirms a move, updates the highlight, ends a resize.
    pub fn tick(&mut self) {
        match std::mem::replace(&mut self.phase, Phase::Idle) {
            Phase::Idle => {}
            Phase::Pending {
                window,
                start,
                maximized,
            } => {
                self.phase = match self.platform.window_rect(window) {
                    // Dragging a maximized window restores it first: a new
                    // size that is not a resize. Wait for the next move.
                    Ok(now)
                        if maximized
                            && size_of(now) != size_of(start)
                            && !self.platform.is_maximized(window).unwrap_or(true) =>
                    {
                        Phase::Pending {
                            window,
                            start: now,
                            maximized: false,
                        }
                    }
                    Ok(now) if size_of(now) != size_of(start) => Phase::Idle,
                    Ok(now) if (now.left, now.top) != (start.left, start.top) => {
                        self.begin_session(window, now)
                    }
                    Ok(_) => Phase::Pending {
                        window,
                        start,
                        maximized,
                    },
                    Err(_) => Phase::Idle,
                };
            }
            Phase::Active(mut session) => {
                let still_move = self
                    .platform
                    .window_rect(session.window)
                    .map(|r| size_of(r) == session.size)
                    .unwrap_or(false);
                if still_move {
                    self.update_highlight(&mut session);
                    self.phase = Phase::Active(session);
                }
            }
        }
        if self.is_active() {
            pump_messages();
        }
    }

    fn begin_session(&self, window: WindowId, rect: PxRect) -> Phase {
        let areas: Vec<MonitorArea> = match self.platform.displays() {
            Ok(list) => list.iter().map(|d| d.area()).collect(),
            Err(_) => return Phase::Idle,
        };
        if areas.is_empty() {
            return Phase::Idle;
        }
        let tiles = build_tiles(&areas, self.layout());
        let mut overlays = Vec::with_capacity(areas.len());
        for (i, area) in areas.iter().enumerate() {
            let Ok(overlay) = OverlayWindow::new(area.monitor, COLOR_KEY, OVERLAY_ALPHA) else {
                return Phase::Idle;
            };
            overlay.enable_tile_paint(COLOR_KEY);
            overlay.set_tiles(
                tiles
                    .iter()
                    .filter(|t| t.display == i)
                    .map(|t| t.zone)
                    .collect(),
            );
            overlay.set_scene(&scene_for(&tiles, &areas, i, None));
            overlay.set_interactive(true);
            overlay.show();
            overlays.push(overlay);
        }
        let mut session = Session {
            window,
            size: size_of(rect),
            areas,
            tiles,
            overlays,
            hot: None,
        };
        self.update_highlight(&mut session);
        Phase::Active(session)
    }

    fn layout(&self) -> TileLayout {
        self.settings.layout
    }

    fn update_highlight(&self, session: &mut Session) {
        let hot = self
            .platform
            .cursor_position()
            .ok()
            .and_then(|(x, y)| hit_test(&session.tiles, x, y));
        if hot == session.hot {
            return;
        }
        session.hot = hot;
        for (i, overlay) in session.overlays.iter().enumerate() {
            overlay.set_scene(&scene_for(&session.tiles, &session.areas, i, hot));
        }
    }

    #[cfg(test)]
    pub fn hot_target(&self) -> Option<PxRect> {
        match &self.phase {
            Phase::Active(s) => s.hot.map(|i| s.tiles[i].target),
            _ => None,
        }
    }

    #[cfg(test)]
    pub fn overlay_count(&self) -> usize {
        match &self.phase {
            Phase::Active(s) => s.overlays.len(),
            _ => 0,
        }
    }
}

/// Rectangles to draw on the overlay of display `index`: every zone, then the
/// target of the hot tile when it is on that display.
fn scene_for(
    tiles: &[Tile],
    areas: &[MonitorArea],
    index: usize,
    hot: Option<usize>,
) -> Vec<(PxRect, u32)> {
    let dpi = areas[index].dpi;
    let mut scene: Vec<(PxRect, u32)> = tiles
        .iter()
        .filter(|t| t.display == index)
        .map(|t| (draw_rect(t.zone, dpi), COLOR_TILE))
        .collect();
    if let Some(h) = hot.map(|i| &tiles[i]).filter(|t| t.display == index) {
        scene.push((draw_rect(h.target, dpi), COLOR_HOT));
    }
    scene
}

#[cfg(test)]
mod tests {
    use super::*;
    use displaywise_platform::drag::DragWatch;
    use displaywise_platform::targets::TileKind;
    use displaywise_platform::{DisplayInfo, PlatformError, Result};
    use std::sync::mpsc::Receiver;
    use std::sync::{Arc, Mutex};

    #[derive(Default)]
    struct World {
        cursor: (i32, i32),
        rect: Option<PxRect>,
        maximized: bool,
        placed: Vec<(WindowId, PxRect)>,
    }

    struct Fake {
        displays: Vec<DisplayInfo>,
        world: Arc<Mutex<World>>,
    }

    impl Platform for Fake {
        fn init_process(&self) -> Result<()> {
            Ok(())
        }
        fn displays(&self) -> Result<Vec<DisplayInfo>> {
            Ok(self.displays.clone())
        }
        fn autostart_enabled(&self) -> Result<bool> {
            Ok(false)
        }
        fn set_autostart(&self, _: bool) -> Result<()> {
            Ok(())
        }
        fn watch_window_drags(&self) -> Result<(DragWatch, Receiver<DragEvent>)> {
            Err(PlatformError::Unsupported)
        }
        fn cursor_position(&self) -> Result<(i32, i32)> {
            Ok(self.world.lock().unwrap().cursor)
        }
        fn window_rect(&self, _: WindowId) -> Result<PxRect> {
            self.world
                .lock()
                .unwrap()
                .rect
                .ok_or(PlatformError::Unsupported)
        }
        fn is_maximized(&self, _: WindowId) -> Result<bool> {
            Ok(self.world.lock().unwrap().maximized)
        }
        fn place_window(&self, w: WindowId, t: PxRect) -> Result<()> {
            self.world.lock().unwrap().placed.push((w, t));
            Ok(())
        }
        fn maximize_window(&self, _: WindowId) -> Result<()> {
            Err(PlatformError::Unsupported)
        }
        fn top_level_windows(&self, _: bool) -> Result<Vec<displaywise_platform::WindowInfo>> {
            Err(PlatformError::Unsupported)
        }
        fn launch(&self, _: &std::path::Path, _: &[String]) -> Result<u32> {
            Err(PlatformError::Unsupported)
        }
        fn toggle_show_desktop(&self) -> Result<()> {
            Err(PlatformError::Unsupported)
        }
        fn mic_muted(&self) -> Result<bool> {
            Err(PlatformError::Unsupported)
        }
        fn set_mic_muted(&self, _: bool) -> Result<()> {
            Err(PlatformError::Unsupported)
        }
        fn set_projection(&self, _: displaywise_platform::ProjectionMode) -> Result<()> {
            Err(PlatformError::Unsupported)
        }
        fn screenshot(
            &self,
            _: displaywise_platform::geometry::PxRect,
            _: &std::path::Path,
        ) -> Result<std::path::PathBuf> {
            Err(PlatformError::Unsupported)
        }
        fn open_screen_recorder(&self) -> Result<()> {
            Err(PlatformError::Unsupported)
        }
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

    fn setup(
        displays: Vec<DisplayInfo>,
        settings: SwitcherSettings,
    ) -> (Controller, Arc<Mutex<World>>) {
        let world = Arc::new(Mutex::new(World {
            rect: Some(PxRect::from_size(300, 300, 200, 150)),
            ..Default::default()
        }));
        let platform = Fake {
            displays,
            world: Arc::clone(&world),
        };
        (Controller::new(Box::new(platform), settings), world)
    }

    fn on() -> SwitcherSettings {
        SwitcherSettings {
            enabled: true,
            layout: TileLayout::default(),
        }
    }

    fn start(window: WindowId) -> DragEvent {
        DragEvent {
            window,
            start: true,
        }
    }

    fn end(window: WindowId) -> DragEvent {
        DragEvent {
            window,
            start: false,
        }
    }

    fn move_window(world: &Arc<Mutex<World>>, dx: i32) {
        let mut w = world.lock().unwrap();
        let r = w.rect.unwrap();
        w.rect = Some(PxRect::from_size(r.left + dx, r.top, 200, 150));
    }

    /// Two displays: one left of the primary (negative coordinates), mixed scale.
    fn two_displays() -> Vec<DisplayInfo> {
        vec![
            display("L", -800, 100, 800, 600, 96),
            display("P", 0, 100, 1000, 600, 144),
        ]
    }

    #[test]
    fn move_shows_one_overlay_per_display_then_drop_places_on_hit_tile() {
        let (mut c, world) = setup(two_displays(), on());
        c.on_drag(start(5));
        assert!(c.is_busy() && !c.is_active(), "pending until a move shows");
        c.tick();
        assert!(!c.is_active(), "no movement yet");
        move_window(&world, 20);
        c.tick();
        assert!(c.is_active());
        assert_eq!(c.overlay_count(), 2);

        // Cursor at the left edge middle of the left display: its left half.
        world.lock().unwrap().cursor = (-790, 400);
        c.tick();
        assert_eq!(c.hot_target(), Some(PxRect::from_size(-800, 100, 400, 600)));
        // Move on to the primary display's top-right corner: a quarter.
        world.lock().unwrap().cursor = (990, 110);
        c.tick();
        assert_eq!(c.hot_target(), Some(PxRect::from_size(500, 100, 500, 300)));

        c.on_drag(end(5));
        assert!(!c.is_busy());
        assert_eq!(c.overlay_count(), 0);
        assert_eq!(
            world.lock().unwrap().placed,
            vec![(5, PxRect::from_size(500, 100, 500, 300))]
        );
    }

    #[test]
    fn dragging_a_maximized_window_restores_it_and_still_shows_overlays() {
        let (mut c, world) = setup(two_displays(), on());
        {
            let mut w = world.lock().unwrap();
            w.rect = Some(PxRect::from_size(-8, 92, 1016, 616));
            w.maximized = true;
        }
        c.on_drag(start(5));
        c.tick();
        // The system restores the window under the cursor: new size and place.
        {
            let mut w = world.lock().unwrap();
            w.rect = Some(PxRect::from_size(300, 92, 200, 150));
            w.maximized = false;
        }
        c.tick();
        assert!(c.is_busy(), "a restore is not a resize");
        assert!(!c.is_active(), "waits for the first move after the restore");
        move_window(&world, 20);
        c.tick();
        assert!(c.is_active());
        assert_eq!(c.overlay_count(), 2);
        world.lock().unwrap().cursor = (990, 110);
        c.tick();
        c.on_drag(end(5));
        assert_eq!(
            world.lock().unwrap().placed,
            vec![(5, PxRect::from_size(500, 100, 500, 300))]
        );
    }

    #[test]
    fn drop_outside_any_tile_leaves_the_window() {
        let (mut c, world) = setup(two_displays(), on());
        c.on_drag(start(5));
        move_window(&world, 20);
        c.tick();
        world.lock().unwrap().cursor = (5000, 5000);
        c.tick();
        assert_eq!(c.hot_target(), None);
        c.on_drag(end(5));
        assert!(world.lock().unwrap().placed.is_empty());
        assert!(!c.is_busy());
    }

    #[test]
    fn a_resize_never_shows_overlays_or_places() {
        let (mut c, world) = setup(two_displays(), on());
        c.on_drag(start(5));
        {
            let mut w = world.lock().unwrap();
            w.rect = Some(PxRect::from_size(300, 300, 260, 150));
            w.cursor = (10, 110);
        }
        c.tick();
        assert!(!c.is_busy());
        c.on_drag(end(5));
        assert!(world.lock().unwrap().placed.is_empty());
    }

    #[test]
    fn a_resize_after_the_move_began_cancels() {
        let (mut c, world) = setup(two_displays(), on());
        c.on_drag(start(5));
        move_window(&world, 10);
        c.tick();
        assert!(c.is_active());
        world.lock().unwrap().rect = Some(PxRect::from_size(310, 300, 400, 300));
        c.tick();
        assert!(!c.is_busy());
    }

    #[test]
    fn click_without_movement_places_nothing() {
        let (mut c, world) = setup(two_displays(), on());
        c.on_drag(start(5));
        c.tick();
        world.lock().unwrap().cursor = (10, 110);
        c.on_drag(end(5));
        assert!(world.lock().unwrap().placed.is_empty());
    }

    #[test]
    fn disabled_switcher_ignores_drags_and_turning_off_cancels() {
        let off = SwitcherSettings {
            enabled: false,
            ..on()
        };
        let (mut c, world) = setup(two_displays(), off);
        c.on_drag(start(5));
        assert!(!c.is_busy());

        c.set_settings(on());
        c.on_drag(start(5));
        move_window(&world, 20);
        c.tick();
        assert!(c.is_active());
        c.set_settings(off);
        assert!(!c.is_busy());
        assert_eq!(c.overlay_count(), 0);
    }

    #[test]
    fn layout_setting_changes_the_targets() {
        let layout = TileLayout {
            halves: false,
            quarters: false,
        };
        let (mut c, world) = setup(
            vec![display("P", 0, 0, 900, 600, 96)],
            SwitcherSettings {
                enabled: true,
                layout,
            },
        );
        c.on_drag(start(9));
        move_window(&world, 30);
        c.tick();
        world.lock().unwrap().cursor = (5, 5);
        c.tick();
        assert_eq!(c.hot_target(), Some(PxRect::from_size(0, 0, 900, 600)));
        c.on_drag(end(9));
        let placed = world.lock().unwrap().placed.clone();
        assert_eq!(placed, vec![(9, PxRect::from_size(0, 0, 900, 600))]);
    }

    #[test]
    fn end_of_another_window_is_ignored() {
        let (mut c, world) = setup(two_displays(), on());
        c.on_drag(start(5));
        move_window(&world, 20);
        c.tick();
        c.on_drag(end(6));
        assert!(c.is_active());
        c.on_drag(end(5));
        assert!(!c.is_busy());
    }

    #[test]
    fn scene_draws_every_zone_and_the_hot_target_on_its_display() {
        let areas: Vec<MonitorArea> = two_displays().iter().map(|d| d.area()).collect();
        let tiles = build_tiles(&areas, TileLayout::default());
        let hot = tiles
            .iter()
            .position(|t| t.display == 1 && t.kind == TileKind::Left);
        let on_hot = scene_for(&tiles, &areas, 1, hot);
        let other = scene_for(&tiles, &areas, 0, hot);
        assert_eq!(on_hot.len(), 10);
        assert_eq!(on_hot.last().unwrap().1, COLOR_HOT);
        assert_eq!(other.len(), 9);
        assert!(other.iter().all(|(_, c)| *c == COLOR_TILE));
    }
}
