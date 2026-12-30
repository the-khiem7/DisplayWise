//! Drag panel state machine. It reacts to drag events, shows the panel under the
//! cursor and a number badge on every display, highlights what is under the
//! cursor, previews where the window will go and places the window when the
//! drag ends.
//!
//! Everything it reads from the system is a read: the cursor position and window
//! rectangles. It sends no input and takes no focus. The system move loop holds
//! the mouse, so the panel never receives a click; what the cursor is over is
//! worked out from the polled cursor position, and once more at the drop.

use super::SwitcherSettings;
use displaywise_platform::geometry::PxRect;
use displaywise_platform::overlay::{draw_badge, draw_panel, draw_preview, pump_messages, Surface};
use displaywise_platform::panel_render::{PanelView, Theme};
use displaywise_platform::switcher_panel::{
    badge_rect, drop_action, moved_enough, next_target, panel_geometry, preview_rect, DisplayArea,
    DropAction, Hit, PanelGeometry,
};
use displaywise_platform::windows_theme::WindowsValues;
use displaywise_platform::{DragEvent, Platform, WindowId};

/// What the controller is doing.
enum Phase {
    /// No drag, or a drag that is not a plain move.
    Idle,
    /// A move/size loop started; the panel waits for proof that it is a move.
    /// `origin` is the window rectangle at the start of the loop, which an
    /// aborted move (Esc) returns to. `maximized`: the window was maximized at
    /// the start, so the system may restore it to its normal size once the
    /// drag begins.
    Pending {
        window: WindowId,
        origin: PxRect,
        start: PxRect,
        maximized: bool,
    },
    /// A move is under way and the panel is up.
    Active(Box<Session>),
}

/// The windows and the state of one drag.
struct Session {
    window: WindowId,
    /// Window size (outer rectangle) while moving; a change means a resize.
    size: (i32, i32),
    /// Window rectangle at the start of the loop.
    origin: PxRect,
    areas: Vec<DisplayArea>,
    geom: PanelGeometry,
    numbers: Vec<u32>,
    target: usize,
    hot: Option<Hit>,
    theme: Theme,
    panel: Surface,
    badges: Vec<Surface>,
    /// Preview window of each display, created when first needed.
    previews: Vec<Option<Surface>>,
    /// The preview on screen now: display index and rectangle.
    preview: Option<(usize, PxRect)>,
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

    /// True while the panel is visible.
    pub fn is_active(&self) -> bool {
        matches!(self.phase, Phase::Active(_))
    }

    /// Applies new settings. A drag in progress is cancelled when the switcher
    /// is turned off.
    pub fn set_settings(&mut self, settings: SwitcherSettings) {
        self.settings = settings;
        if !settings.enabled {
            self.cancel();
        }
    }

    /// Drops any drag in progress and removes the panel and the badges.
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
                    origin: start,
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
        let window = session.window;
        // An aborted move (Esc) puts the window back where it started: nothing to do.
        let aborted = self
            .platform
            .window_rect(window)
            .map(|r| r == session.origin)
            .unwrap_or(true);
        let action = if aborted {
            DropAction::Stay
        } else {
            let hit = self
                .platform
                .cursor_position()
                .ok()
                .and_then(|(x, y)| session.geom.hit(x, y));
            let target = next_target(session.target, hit);
            let frame = self.platform.window_frame(window).ok();
            match frame {
                Some(frame) => drop_action(&session.areas, target, hit, frame),
                None => DropAction::Stay,
            }
        };
        // Remove the panel and the badges before the window moves.
        drop(session);
        match action {
            DropAction::Stay => {}
            DropAction::Place(target) => {
                if let Err(e) = self.platform.place_window(window, target) {
                    eprintln!("could not place window: {e}");
                }
            }
            DropAction::Maximize { restore, .. } => {
                // Move the restored window onto the target display first, so the
                // system maximizes it there and keeps a sensible restore size.
                if let Err(e) = self.platform.place_window(window, restore) {
                    eprintln!("could not move window: {e}");
                }
                if let Err(e) = self.platform.maximize_window(window) {
                    eprintln!("could not maximize window: {e}");
                }
            }
        }
    }

    /// Follows the drag: confirms a move, updates the highlight, ends a resize.
    pub fn tick(&mut self) {
        match std::mem::replace(&mut self.phase, Phase::Idle) {
            Phase::Idle => {}
            Phase::Pending {
                window,
                origin,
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
                            origin,
                            start: now,
                            maximized: false,
                        }
                    }
                    Ok(now) if size_of(now) != size_of(start) => Phase::Idle,
                    Ok(now) if moved_enough((start.left, start.top), (now.left, now.top)) => {
                        self.begin_session(window, origin, now)
                    }
                    Ok(_) => Phase::Pending {
                        window,
                        origin,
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

    /// Builds the panel and the badges once, when the window has started to move.
    fn begin_session(&self, window: WindowId, origin: PxRect, outer: PxRect) -> Phase {
        let mut areas: Vec<DisplayArea> = match self.platform.displays() {
            Ok(list) => displaywise_platform::panel_areas(&list),
            Err(_) => return Phase::Idle,
        };
        areas.sort_by_key(|a| a.number);
        let frame = self.platform.window_frame(window).unwrap_or(outer);
        let cursor = self
            .platform
            .cursor_position()
            .unwrap_or(((frame.left + frame.right) / 2, frame.top));
        let Some(geom) = panel_geometry(&areas, cursor, frame) else {
            return Phase::Idle;
        };
        // read-only: the Windows app mode when the setting follows it
        let theme = Theme::for_setting(self.settings.mode, &WindowsValues);
        let numbers: Vec<u32> = areas.iter().map(|a| a.number).collect();
        let Ok(panel) = Surface::new("DisplayWise panel") else {
            return Phase::Idle;
        };
        let mut badges = Vec::new();
        for _ in &areas {
            let Ok(b) = Surface::new("DisplayWise badge") else {
                return Phase::Idle;
            };
            badges.push(b);
        }
        let previews = areas.iter().map(|_| None).collect();
        let mut session = Session {
            window,
            size: size_of(outer),
            origin,
            target: geom.window_display,
            hot: None,
            geom,
            numbers,
            areas,
            theme,
            panel,
            badges,
            previews,
            preview: None,
        };
        if let Ok((x, y)) = self.platform.cursor_position() {
            let hit = session.geom.hit(x, y);
            session.hot = hit;
            session.target = next_target(session.target, hit);
        }
        draw_all(&session);
        update_preview(&mut session);
        session.panel.show();
        for b in &session.badges {
            b.show();
        }
        Phase::Active(Box::new(session))
    }

    /// Redraws what changed after the cursor moved.
    fn update_highlight(&self, session: &mut Session) {
        let Ok((x, y)) = self.platform.cursor_position() else {
            return;
        };
        let hit = session.geom.hit(x, y);
        let target = next_target(session.target, hit);
        if hit == session.hot && target == session.target {
            return;
        }
        let target_changed = target != session.target;
        session.hot = hit;
        session.target = target;
        draw_panel_now(session);
        if target_changed {
            draw_badges_now(session);
        }
        update_preview(session);
    }

    #[cfg(test)]
    pub fn hot(&self) -> Option<Hit> {
        match &self.phase {
            Phase::Active(s) => s.hot,
            _ => None,
        }
    }

    #[cfg(test)]
    pub fn target(&self) -> Option<usize> {
        match &self.phase {
            Phase::Active(s) => Some(s.target),
            _ => None,
        }
    }

    #[cfg(test)]
    pub fn geometry(&self) -> Option<PanelGeometry> {
        match &self.phase {
            Phase::Active(s) => Some(s.geom.clone()),
            _ => None,
        }
    }

    #[cfg(test)]
    pub fn preview(&self) -> Option<(usize, PxRect)> {
        match &self.phase {
            Phase::Active(s) => s.preview,
            _ => None,
        }
    }

    #[cfg(test)]
    pub fn surface_count(&self) -> usize {
        match &self.phase {
            Phase::Active(s) => 1 + s.badges.len(),
            _ => 0,
        }
    }
}

fn draw_panel_now(session: &Session) {
    let view = PanelView {
        numbers: session.numbers.clone(),
        target: session.target,
        hot: session.hot,
    };
    if let Err(e) = draw_panel(&session.panel, &session.geom, &view, &session.theme) {
        eprintln!("panel not drawn: {e}");
    }
}

fn draw_badges_now(session: &Session) {
    for (i, badge) in session.badges.iter().enumerate() {
        let area = &session.areas[i];
        let rect = badge_rect(area);
        if let Err(e) = draw_badge(
            badge,
            rect,
            area.number,
            i == session.target,
            area.dpi,
            &session.theme,
        ) {
            eprintln!("badge not drawn: {e}");
        }
    }
}

/// Shows, moves or hides the preview so it matches what the cursor is over.
fn update_preview(session: &mut Session) {
    let want = preview_rect(&session.areas, session.target, session.hot);
    if want == session.preview {
        return;
    }
    if let Some((old, _)) = session.preview {
        if want.map(|(d, _)| d) != Some(old) {
            if let Some(Some(s)) = session.previews.get(old) {
                s.hide();
            }
        }
    }
    session.preview = None;
    let Some((display, rect)) = want else {
        return;
    };
    let Some(slot) = session.previews.get_mut(display) else {
        return;
    };
    if slot.is_none() {
        match Surface::new("DisplayWise preview") {
            Ok(s) => *slot = Some(s),
            Err(e) => {
                eprintln!("preview not created: {e}");
                return;
            }
        }
    }
    if let Some(s) = slot {
        let dpi = session.areas[display].dpi;
        match draw_preview(s, rect, dpi, &session.theme) {
            Ok(()) => {
                s.show();
                // keep the panel and the badges above the preview
                session.panel.show();
                for b in &session.badges {
                    b.show();
                }
                session.preview = Some((display, rect));
            }
            Err(e) => eprintln!("preview not drawn: {e}"),
        }
    }
}

fn draw_all(session: &Session) {
    draw_panel_now(session);
    draw_badges_now(session);
}
#[cfg(test)]
mod tests {
    use super::*;
    use displaywise_platform::drag::DragWatch;
    use displaywise_platform::switcher_panel::Region;
    use displaywise_platform::{DisplayInfo, PlatformError, Result};
    use std::sync::mpsc::Receiver;
    use std::sync::{Arc, Mutex};

    #[derive(Default)]
    struct World {
        cursor: (i32, i32),
        rect: Option<PxRect>,
        maximized: bool,
        placed: Vec<(WindowId, PxRect)>,
        maximized_calls: Vec<WindowId>,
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
        fn maximize_window(&self, w: WindowId) -> Result<()> {
            self.world.lock().unwrap().maximized_calls.push(w);
            Ok(())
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
            mode: Default::default(),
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
        w.rect = Some(PxRect::from_size(
            r.left + dx,
            r.top,
            r.width() as u32,
            r.height() as u32,
        ));
    }

    /// Two displays: number 1 is the primary at 144 dpi, number 2 sits left of
    /// it (negative coordinates) at 96 dpi. The list order is not the number order.
    fn two_displays() -> Vec<DisplayInfo> {
        vec![
            display(r"\\.\DISPLAY2", -800, 100, 800, 600, 96),
            display(r"\\.\DISPLAY1", 0, 100, 1000, 600, 144),
        ]
    }

    fn centre(r: PxRect) -> (i32, i32) {
        ((r.left + r.right) / 2, (r.top + r.bottom) / 2)
    }

    fn cell_centre(c: &Controller, region: Region) -> (i32, i32) {
        centre(c.geometry().unwrap().region_cell(region))
    }

    fn button_centre(c: &Controller, display: usize) -> (i32, i32) {
        let g = c.geometry().unwrap();
        centre(g.buttons.iter().find(|(i, _)| *i == display).unwrap().1)
    }

    fn begin(c: &mut Controller, world: &Arc<Mutex<World>>) {
        c.on_drag(start(5));
        // the cursor sits on the title bar of the window on the first display
        world.lock().unwrap().cursor = (350, 310);
        move_window(world, 20);
        c.tick();
        assert!(c.is_active());
    }

    #[test]
    fn move_shows_the_panel_and_a_badge_per_display_then_a_region_drop_places() {
        let (mut c, world) = setup(two_displays(), on());
        c.on_drag(start(5));
        assert!(c.is_busy() && !c.is_active(), "pending until a move shows");
        c.tick();
        assert!(!c.is_active(), "no movement yet");
        world.lock().unwrap().cursor = (350, 310);
        move_window(&world, 20);
        c.tick();
        assert!(c.is_active());
        assert_eq!(c.surface_count(), 3, "panel and two badges");
        // The panel is centred under the cursor, 72 px (48 points at 150 percent) below it.
        let g = c.geometry().unwrap();
        assert_eq!(g.bounds.top, 310 + 72);
        assert!(((g.bounds.left + g.bounds.right) / 2 - 350).abs() <= 1 || g.bounds.left == 24);
        // The window is on display number 1 (list index 0 after sorting by number).
        assert_eq!(c.target(), Some(0));

        world.lock().unwrap().cursor = cell_centre(&c, Region::Left);
        c.tick();
        assert_eq!(c.hot(), Some(Hit::Region(Region::Left)));
        c.on_drag(end(5));
        assert!(!c.is_busy());
        assert_eq!(c.surface_count(), 0);
        assert_eq!(
            world.lock().unwrap().placed,
            vec![(5, PxRect::from_size(0, 100, 500, 600))]
        );
    }

    #[test]
    fn hovering_a_display_button_sets_the_target_and_a_region_drop_goes_there() {
        let (mut c, world) = setup(two_displays(), on());
        begin(&mut c, &world);
        world.lock().unwrap().cursor = button_centre(&c, 1);
        c.tick();
        assert_eq!(c.target(), Some(1));
        // Travel to a region: the target stays the second display.
        world.lock().unwrap().cursor = cell_centre(&c, Region::TopRight);
        c.tick();
        assert_eq!(c.target(), Some(1));
        c.on_drag(end(5));
        assert_eq!(
            world.lock().unwrap().placed,
            vec![(5, PxRect::from_size(-400, 100, 400, 300))]
        );
    }

    #[test]
    fn drop_on_a_display_button_moves_the_window_there_and_maximizes_it() {
        let (mut c, world) = setup(two_displays(), on());
        begin(&mut c, &world);
        world.lock().unwrap().cursor = button_centre(&c, 1);
        c.tick();
        // The whole work area of that display is previewed.
        let (d, r) = c.preview().unwrap();
        assert_eq!(d, 1);
        assert_eq!(
            r,
            PxRect::from_size(-800 + 12, 100 + 12, 800 - 24, 600 - 24)
        );
        c.on_drag(end(5));
        // 200x150 at 144 dpi becomes 133x100 at 96 dpi on the other display, then maximized.
        let w = world.lock().unwrap();
        assert_eq!(w.placed, vec![(5, PxRect::from_size(-544, 300, 133, 100))]);
        assert_eq!(w.maximized_calls, vec![5]);
    }

    #[test]
    fn a_region_hover_previews_the_target_and_nothing_else_does() {
        let (mut c, world) = setup(two_displays(), on());
        begin(&mut c, &world);
        assert_eq!(c.preview(), None);
        world.lock().unwrap().cursor = cell_centre(&c, Region::Right);
        c.tick();
        // display 1 at 144 dpi: inset 18 px
        assert_eq!(
            c.preview(),
            Some((0, PxRect::from_size(500 + 18, 100 + 18, 500 - 36, 600 - 36)))
        );
        world.lock().unwrap().cursor = (5000, 5000);
        c.tick();
        assert_eq!(c.preview(), None);
        world.lock().unwrap().cursor = cell_centre(&c, Region::Top);
        c.tick();
        assert!(c.preview().is_some());
        c.on_drag(end(5));
        assert_eq!(c.preview(), None);
        assert_eq!(c.surface_count(), 0);
    }

    #[test]
    fn the_panel_waits_for_4_pixels_of_movement() {
        let (mut c, world) = setup(two_displays(), on());
        c.on_drag(start(5));
        move_window(&world, 3);
        c.tick();
        assert!(c.is_busy() && !c.is_active(), "3 px is not enough");
        move_window(&world, 1);
        c.tick();
        assert!(c.is_active(), "4 px shows the panel");
    }

    #[test]
    fn the_panel_is_fixed_while_the_window_keeps_moving() {
        let (mut c, world) = setup(two_displays(), on());
        begin(&mut c, &world);
        let before = c.geometry().unwrap();
        move_window(&world, 120);
        c.tick();
        assert!(c.is_active());
        assert_eq!(c.geometry().unwrap(), before);
    }

    #[test]
    fn dragging_a_maximized_window_restores_it_and_still_shows_the_panel() {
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
        assert_eq!(c.surface_count(), 3);
        world.lock().unwrap().cursor = cell_centre(&c, Region::BottomRight);
        c.tick();
        c.on_drag(end(5));
        assert_eq!(
            world.lock().unwrap().placed,
            vec![(5, PxRect::from_size(500, 400, 500, 300))]
        );
    }

    #[test]
    fn drop_outside_the_panel_leaves_the_window() {
        let (mut c, world) = setup(two_displays(), on());
        begin(&mut c, &world);
        world.lock().unwrap().cursor = (5000, 5000);
        c.tick();
        assert_eq!(c.hot(), None);
        c.on_drag(end(5));
        assert!(world.lock().unwrap().placed.is_empty());
        assert!(!c.is_busy());
    }

    #[test]
    fn an_aborted_move_places_nothing_even_over_a_region() {
        let (mut c, world) = setup(two_displays(), on());
        begin(&mut c, &world);
        world.lock().unwrap().cursor = cell_centre(&c, Region::Left);
        c.tick();
        // Esc ends the loop with the window back where it started.
        world.lock().unwrap().rect = Some(PxRect::from_size(300, 300, 200, 150));
        c.on_drag(end(5));
        assert!(world.lock().unwrap().placed.is_empty());
        assert!(!c.is_busy());
        assert_eq!(c.surface_count(), 0);
    }

    #[test]
    fn a_resize_never_shows_the_panel_or_places() {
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
    fn a_resize_after_the_move_began_removes_the_panel() {
        let (mut c, world) = setup(two_displays(), on());
        begin(&mut c, &world);
        world.lock().unwrap().rect = Some(PxRect::from_size(320, 300, 400, 300));
        c.tick();
        assert!(!c.is_busy());
        assert_eq!(c.surface_count(), 0);
    }

    #[test]
    fn click_without_movement_shows_nothing_and_places_nothing() {
        let (mut c, world) = setup(two_displays(), on());
        c.on_drag(start(5));
        c.tick();
        assert!(!c.is_active());
        world.lock().unwrap().cursor = (10, 110);
        c.on_drag(end(5));
        assert!(world.lock().unwrap().placed.is_empty());
    }

    #[test]
    fn one_display_shows_the_panel_with_one_button_and_a_badge() {
        let (mut c, world) = setup(vec![display(r"\\.\DISPLAY1", 0, 0, 900, 600, 96)], on());
        begin(&mut c, &world);
        assert_eq!(c.surface_count(), 2, "panel and one badge");
        assert_eq!(c.geometry().unwrap().buttons.len(), 1);
        assert_eq!(c.target(), Some(0));
        world.lock().unwrap().cursor = cell_centre(&c, Region::Bottom);
        c.tick();
        c.on_drag(end(5));
        assert_eq!(
            world.lock().unwrap().placed,
            vec![(5, PxRect::from_size(0, 300, 900, 300))]
        );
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
        begin(&mut c, &world);
        c.set_settings(off);
        assert!(!c.is_busy());
        assert_eq!(c.surface_count(), 0);
    }

    #[test]
    fn end_of_another_window_is_ignored() {
        let (mut c, world) = setup(two_displays(), on());
        begin(&mut c, &world);
        c.on_drag(end(6));
        assert!(c.is_active());
        c.on_drag(end(5));
        assert!(!c.is_busy());
    }
}
