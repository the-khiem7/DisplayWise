//! Product-level tests of the settings window, run headless: the pages are
//! reached with the mouse and the keyboard, every page has named controls
//! and shows no path, settings changes come out as effects, the welcome
//! shows once.

use super::model::{Effect, Page};
use super::snapshot::{base_env, context, sample_groups, shots};
use super::SettingsUi;
use crate::config::Config;
use displaywise_platform::theme::Theme;
use eframe::egui::{self, accesskit, Event, Key, Modifiers, RawInput, Role};

const SIZE: egui::Vec2 = egui::vec2(880.0, 608.0);

fn input(events: Vec<Event>) -> RawInput {
    RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, SIZE)),
        events,
        ..Default::default()
    }
}

/// Every shape of a frame, groups opened.
fn flatten(shape: &egui::Shape, out: &mut Vec<egui::Shape>) {
    match shape {
        egui::Shape::Vec(v) => v.iter().for_each(|s| flatten(s, out)),
        s => out.push(s.clone()),
    }
}

struct Run {
    ctx: egui::Context,
    ui: SettingsUi,
    config: Config,
    env: super::Env,
    effects: Vec<Effect>,
    /// What the window reports for the native window focus.
    window_focused: bool,
}

impl Run {
    fn new(config: Config) -> Self {
        let ctx = context(&Theme::LIGHT);
        ctx.enable_accesskit();
        Self {
            ui: SettingsUi::new(&config),
            ctx,
            config,
            env: base_env(),
            effects: Vec::new(),
            window_focused: true,
        }
    }

    fn frame(&mut self, events: Vec<Event>) -> Vec<accesskit::Node> {
        let (ui, config, env) = (&mut self.ui, &mut self.config, &self.env);
        let mut fx = Vec::new();
        let mut raw = input(events);
        raw.focused = self.window_focused;
        let mut out = self.ctx.run_ui(raw, |root| {
            fx.extend(ui.show(root, config, env));
        });
        out.textures_delta.clear();
        LAST_SHAPES.with(|s| {
            let mut all = Vec::new();
            for c in &out.shapes {
                flatten(&c.shape, &mut all);
            }
            *s.borrow_mut() = all;
        });
        self.effects.extend(fx);
        match out.platform_output.accesskit_update {
            Some(u) => {
                LAST_IDS
                    .with(|ids| *ids.borrow_mut() = u.nodes.iter().map(|(id, _)| *id).collect());
                u.nodes.into_iter().map(|(_, n)| n).collect()
            }
            None => Vec::new(),
        }
    }

    fn settle(&mut self) -> Vec<accesskit::Node> {
        let mut last = Vec::new();
        for _ in 0..3 {
            let n = self.frame(vec![]);
            if !n.is_empty() {
                last = n;
            }
        }
        last
    }

    fn click(&mut self, at: egui::Pos2) {
        self.frame(vec![Event::PointerMoved(at)]);
        for pressed in [true, false] {
            self.frame(vec![Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            }]);
        }
    }

    fn key(&mut self, k: Key) {
        self.frame(vec![Event::Key {
            key: k,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]);
    }
}

fn config() -> Config {
    Config {
        first_run_seen: true,
        groups: sample_groups(),
        ..Config::default()
    }
}

fn find<'a>(nodes: &'a [accesskit::Node], role: Role, label: &str) -> Option<&'a accesskit::Node> {
    nodes
        .iter()
        .find(|n| n.role() == role && n.label() == Some(label))
}

/// The point of the nav item of a page (the shell's fixed layout).
fn nav_point(page: Page) -> egui::Pos2 {
    if page == Page::About {
        egui::pos2(100.0, 608.0 - 8.0 - 18.0)
    } else {
        egui::pos2(100.0, 53.0 + page.index() as f32 * 38.0 + 18.0)
    }
}

#[test]
fn every_page_is_reached_from_the_navigation_by_mouse_and_keyboard() {
    let mut r = Run::new(config());
    r.settle();
    for page in Page::ALL {
        r.click(nav_point(page));
        assert_eq!(r.ui.page, page, "a click opens {page:?}");
        let nodes = r.settle();
        let tab = find(&nodes, Role::Tab, page.title()).expect("nav item");
        assert_eq!(tab.is_selected(), Some(true));
        assert!(
            find(&nodes, Role::Heading, page.title()).is_some(),
            "title of {page:?}"
        );
    }
    // Arrow keys walk the pages from the focused nav item.
    r.click(nav_point(Page::General));
    r.key(Key::ArrowDown);
    assert_eq!(r.ui.page, Page::Switcher);
    r.key(Key::ArrowDown);
    r.key(Key::ArrowDown);
    assert_eq!(r.ui.page, Page::Hotkeys);
    r.key(Key::End);
    assert_eq!(r.ui.page, Page::About);
    r.key(Key::ArrowUp);
    assert_eq!(r.ui.page, Page::AppGroups);
    assert!(r.effects.is_empty(), "moving between pages changes nothing");
}

#[test]
fn tab_reaches_every_control_of_a_page_in_reading_order() {
    let mut r = Run::new(config());
    r.ui.page = Page::General;
    r.settle();
    let mut names = Vec::new();
    for _ in 0..14 {
        r.key(Key::Tab);
        let nodes = r.settle();
        if let Some(id) = r.ctx.memory(|m| m.focused()) {
            let aid = id.accesskit_id();
            if let Some(l) = nodes
                .iter()
                .zip(node_ids(&r))
                .find(|(_, nid)| *nid == aid)
                .and_then(|(n, _)| n.label().map(str::to_owned))
            {
                names.push(l);
            }
        }
    }
    let pos = |label: &str| names.iter().position(|n| n == label);
    let order = [
        "Start with Windows",
        "Theme",
        "Accent colour",
        "Open folder",
        "Reset...",
    ];
    let found: Vec<_> = order.iter().map(|l| pos(l)).collect();
    assert!(found.iter().all(Option::is_some), "focus order {names:?}");
    assert!(
        found.windows(2).all(|w| w[0] < w[1]),
        "reading order {names:?}"
    );
}

/// The node ids of the last tree update, in the order of its nodes.
fn node_ids(r: &Run) -> Vec<accesskit::NodeId> {
    LAST_IDS.with(|ids| {
        let _ = r;
        ids.borrow().clone()
    })
}

thread_local! {
    static LAST_IDS: std::cell::RefCell<Vec<accesskit::NodeId>> = const { std::cell::RefCell::new(Vec::new()) };
    static LAST_SHAPES: std::cell::RefCell<Vec<egui::Shape>> = const { std::cell::RefCell::new(Vec::new()) };
}
#[test]
fn every_page_names_its_controls_and_shows_no_path_or_user_name() {
    let user = std::env::var("USERNAME").unwrap_or_default().to_lowercase();
    for mut shot in shots() {
        let ctx = context(&Theme::DARK);
        ctx.enable_accesskit();
        let mut nodes = Vec::new();
        for _ in 0..3 {
            let mut out = ctx.run_ui(input(vec![]), |ui| {
                let _ = shot.ui.show(ui, &mut shot.config, &shot.env);
            });
            out.textures_delta.clear();
            if let Some(u) = out.platform_output.accesskit_update {
                nodes = u.nodes.into_iter().map(|(_, n)| n).collect();
            }
        }
        for n in &nodes {
            if matches!(
                n.role(),
                Role::Button
                    | Role::Switch
                    | Role::Tab
                    | Role::Link
                    | Role::RadioButton
                    | Role::CheckBox
            ) {
                assert!(
                    n.label().is_some_and(|l| !l.is_empty()),
                    "{}: unnamed {:?}",
                    shot.name,
                    n.role()
                );
            }
            for text in [n.label(), n.description(), n.value()]
                .into_iter()
                .flatten()
            {
                assert!(!text.contains(":\\Users"), "{}: path in {text}", shot.name);
                assert!(
                    !text.contains("C:\\Apps"),
                    "{}: program path in {text}",
                    shot.name
                );
                if !user.is_empty() {
                    assert!(
                        !text.to_lowercase().contains(&user),
                        "{}: user name",
                        shot.name
                    );
                }
            }
        }
    }
}

#[test]
fn a_hotkey_problem_puts_a_warning_on_the_nav_and_a_line_on_the_row() {
    let mut c = config();
    c.hotkeys.lock_cursor = "Ctrl+Shift+K".into();
    let mut r = Run::new(c);
    r.env.cursor.hotkey_status = "Ctrl+Shift+K is taken by another program (code 1409)".into();
    let nodes = r.settle();
    let tab = find(&nodes, Role::Tab, "Hotkeys").unwrap();
    assert_eq!(tab.description(), Some("A hotkey does not work"));
    r.click(nav_point(Page::Hotkeys));
    let nodes = r.settle();
    assert!(nodes.iter().any(|n| n.role() == Role::Label
        && n.value() == Some("Windows did not accept Ctrl+Shift+K. Another app may use it.")));
    assert!(find(&nodes, Role::Button, "Lock cursor hotkey").is_some());
    // Restore puts the defaults back and the problem goes with the new value.
    let restore = nodes
        .iter()
        .find(|n| n.label() == Some("Restore default hotkeys"))
        .and_then(|n| n.bounds())
        .expect("restore button");
    r.click(egui::pos2(
        ((restore.x0 + restore.x1) / 2.0) as f32,
        ((restore.y0 + restore.y1) / 2.0) as f32,
    ));
    // the feature registers the new combination and reports no problem
    r.env.cursor.hotkey_status.clear();
    assert_eq!(r.config.hotkeys.lock_cursor, "Ctrl+Alt+L");
    assert!(r.effects.contains(&Effect::ConfigChanged));
    let nodes = r.settle();
    assert!(find(&nodes, Role::Tab, "Hotkeys")
        .unwrap()
        .description()
        .is_none());
}

#[test]
fn switches_change_the_configuration_and_ask_for_a_save() {
    let mut r = Run::new(config());
    r.ui.page = Page::Switcher;
    let nodes = r.settle();
    let sw = nodes
        .iter()
        .find(|n| n.role() == Role::Switch)
        .expect("layout panel switch");
    let b = sw.bounds().unwrap();
    r.click(egui::pos2(
        ((b.x0 + b.x1) / 2.0) as f32,
        ((b.y0 + b.y1) / 2.0) as f32,
    ));
    assert!(!r.config.switcher.enabled);
    assert_eq!(r.effects, vec![Effect::ConfigChanged]);
    // Start with Windows is an effect for the app, never a direct write.
    let mut r = Run::new(config());
    let nodes = r.settle();
    let sw = find(&nodes, Role::Switch, "Start with Windows").unwrap();
    let b = sw.bounds().unwrap();
    r.click(egui::pos2(
        ((b.x0 + b.x1) / 2.0) as f32,
        ((b.y0 + b.y1) / 2.0) as f32,
    ));
    assert_eq!(r.effects, vec![Effect::SetAutostart(false)]);
}

#[test]
fn the_welcome_shows_once_and_done_marks_it_seen() {
    let mut r = Run::new(Config::default());
    let nodes = r.settle();
    assert!(r.ui.first_run);
    assert!(find(&nodes, Role::Heading, "Welcome to DisplayWise").is_some());
    let done = find(&nodes, Role::Button, "Done")
        .and_then(|n| n.bounds())
        .unwrap();
    r.click(egui::pos2(
        ((done.x0 + done.x1) / 2.0) as f32,
        ((done.y0 + done.y1) / 2.0) as f32,
    ));
    assert!(!r.ui.first_run && r.config.first_run_seen);
    assert!(r.effects.contains(&Effect::ConfigChanged));
    assert!(r
        .effects
        .contains(&Effect::FirstRunDone { settings: false }));
    // A configuration that has seen it opens on the pages.
    assert!(!SettingsUi::new(&r.config).first_run);
}

#[test]
fn deleting_a_group_asks_first() {
    let mut r = Run::new(config());
    r.ui.page = Page::AppGroups;
    let nodes = r.settle();
    let del = find(&nodes, Role::Button, "Delete Code")
        .and_then(|n| n.bounds())
        .unwrap();
    r.click(egui::pos2(
        ((del.x0 + del.x1) / 2.0) as f32,
        ((del.y0 + del.y1) / 2.0) as f32,
    ));
    assert_eq!(r.config.groups.len(), 2, "nothing deleted yet");
    let nodes = r.settle();
    assert!(find(&nodes, Role::Dialog, "Delete Code?").is_some());
    let yes = find(&nodes, Role::Button, "Delete")
        .and_then(|n| n.bounds())
        .unwrap();
    r.click(egui::pos2(
        ((yes.x0 + yes.x1) / 2.0) as f32,
        ((yes.y0 + yes.y1) / 2.0) as f32,
    ));
    assert_eq!(r.config.groups.len(), 1);
    assert_eq!(r.effects, vec![Effect::ConfigChanged]);
}

#[test]
fn the_pages_render_without_a_window_at_both_scales() {
    for (theme, scale) in [(Theme::LIGHT, 1.0), (Theme::DARK, 1.15)] {
        for mut shot in shots()
            .into_iter()
            .filter(|s| ["general", "group-editor", "first-run"].contains(&s.name))
        {
            let (w, h, rgb) = super::snapshot::render(&mut shot, &theme, scale);
            assert_eq!(w, (shot.size[0] * scale).round() as usize);
            assert_eq!(h, (shot.size[1] * scale).round() as usize);
            let accent = theme.palette.accent_default;
            let lit = rgb
                .chunks(3)
                .filter(|p| {
                    (p[0] as i32 - accent.r as i32).abs() < 4
                        && (p[1] as i32 - accent.g as i32).abs() < 4
                        && (p[2] as i32 - accent.b as i32).abs() < 4
                })
                .count();
            assert!(lit > 200, "{}: accent painted ({lit})", shot.name);
        }
    }
}

fn center(b: accesskit::Rect) -> egui::Pos2 {
    egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32)
}

fn press_with(r: &mut Run, k: Key, modifiers: Modifiers) {
    r.frame(vec![Event::Key {
        key: k,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }]);
}

/// The window takes input while Windows reports another window active, as
/// it does for input sent to a background window or a focus notice that
/// comes after the click.
fn inactive(r: &mut Run) {
    r.window_focused = false;
}

#[test]
fn a_click_on_the_hotkey_box_starts_capture_and_saves_the_combination() {
    for active in [true, false] {
        let mut r = Run::new(config());
        if !active {
            inactive(&mut r);
        }
        r.settle();
        r.click(nav_point(Page::Hotkeys));
        let nodes = r.settle();
        let b = find(&nodes, Role::Button, "Open the quick panel hotkey")
            .and_then(|n| n.bounds())
            .expect("quick panel hotkey box");
        // A real pointer: move, press, release on the box, then on its Edit
        // text; the frames after the click keep capture mode.
        for at in [center(b), egui::pos2(b.x1 as f32 - 12.0, center(b).y)] {
            r.ui.hotkeys.captures[0].capturing = false;
            r.click(at);
            let nodes = r.settle();
            assert!(
                r.ui.hotkeys.captures[0].capturing,
                "a click at {at:?} starts capture (active window {active})"
            );
            assert!(
                nodes
                    .iter()
                    .any(|n| n.description() == Some("Press a combination")),
                "the box says Press a combination"
            );
        }
        assert!(
            r.effects.contains(&Effect::PauseHotkeys(true)),
            "the app's own hotkeys stop while the box captures"
        );
        let ctrl_alt = Modifiers {
            ctrl: true,
            alt: true,
            ..Modifiers::NONE
        };
        press_with(&mut r, Key::K, ctrl_alt);
        r.settle();
        assert!(!r.ui.hotkeys.captures[0].capturing);
        assert_eq!(r.config.hotkeys.quick_panel, "Ctrl+Alt+K");
        assert!(r.effects.contains(&Effect::ConfigChanged));
        assert_eq!(
            r.effects.last(),
            Some(&Effect::PauseHotkeys(false)),
            "the hotkeys come back after the capture"
        );
    }
}

#[test]
fn capture_ends_when_the_person_leaves_the_window_or_clicks_elsewhere() {
    let mut r = Run::new(config());
    r.ui.page = Page::Hotkeys;
    let nodes = r.settle();
    let b = find(&nodes, Role::Button, "Open the quick panel hotkey")
        .and_then(|n| n.bounds())
        .unwrap();
    r.click(center(b));
    assert!(r.ui.hotkeys.captures[0].capturing);
    r.frame(vec![Event::WindowFocused(false)]);
    assert!(!r.ui.hotkeys.captures[0].capturing, "alt-tab away cancels");
    r.click(center(b));
    assert!(r.ui.hotkeys.captures[0].capturing);
    r.click(egui::pos2(500.0, 400.0));
    assert!(
        !r.ui.hotkeys.captures[0].capturing,
        "a click elsewhere cancels"
    );
    assert_eq!(r.config.hotkeys.quick_panel, "Ctrl+Alt+P", "nothing saved");
    // A window that hides while capturing gives the hotkeys back.
    r.click(center(b));
    r.settle();
    assert!(r.ui.end_capture());
    assert!(!r.ui.hotkeys.captures[0].capturing);
}

#[test]
fn tab_on_the_hotkeys_page_shows_a_focus_ring_on_the_hotkey_box() {
    for active in [true, false] {
        let mut r = Run::new(config());
        if !active {
            inactive(&mut r);
        }
        r.ui.page = Page::Hotkeys;
        r.settle();
        let mut labels = Vec::new();
        for _ in 0..12 {
            r.key(Key::Tab);
            let nodes = r.settle();
            if let Some(id) = r.ctx.memory(|m| m.focused()) {
                let aid = id.accesskit_id();
                if let Some(l) = nodes
                    .iter()
                    .zip(node_ids(&r))
                    .find(|(_, nid)| *nid == aid)
                    .and_then(|(n, _)| n.label().map(str::to_owned))
                {
                    labels.push(l);
                }
            }
            if labels.last().map(String::as_str) == Some("Open the quick panel hotkey") {
                break;
            }
        }
        assert_eq!(
            labels.last().map(String::as_str),
            Some("Open the quick panel hotkey"),
            "Tab reaches the box: {labels:?}"
        );
        // The ring is painted: the outer ring colour shows just outside the box.
        let nodes = r.settle();
        let b = find(&nodes, Role::Button, "Open the quick panel hotkey")
            .and_then(|n| n.bounds())
            .unwrap();
        assert!(
            ring_painted(&r, b),
            "a focus ring around the box (active window {active})"
        );
        // Enter on the focused box starts capture as a click does.
        r.key(Key::Enter);
        assert!(r.ui.hotkeys.captures[0].capturing);
    }
}

/// True when the last frame painted a stroke in the focus ring colour
/// around `b`.
fn ring_painted(r: &Run, b: accesskit::Rect) -> bool {
    let ring = crate::ui::c32(crate::ui::widgets::theme(&r.ctx).palette.focus_outer);
    let want = egui::Rect::from_min_max(
        egui::pos2(b.x0 as f32, b.y0 as f32),
        egui::pos2(b.x1 as f32, b.y1 as f32),
    );
    LAST_SHAPES.with(|s| {
        s.borrow().iter().any(|shape| match shape {
            egui::Shape::Rect(rs) => {
                rs.stroke.color == ring && rs.rect.contains_rect(want) && rs.rect != want
            }
            _ => false,
        })
    })
}

#[test]
fn the_welcome_window_fits_its_content() {
    let size = super::first_run::SIZE;
    let ctx = context(&Theme::LIGHT);
    ctx.enable_accesskit();
    let mut ui = SettingsUi::new(&Config::default());
    let (mut config, env) = (Config::default(), base_env());
    let mut nodes = Vec::new();
    for _ in 0..3 {
        let mut out = ctx.run_ui(
            RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(size[0], size[1]),
                )),
                ..Default::default()
            },
            |root| {
                let _ = ui.show(root, &mut config, &env);
            },
        );
        out.textures_delta.clear();
        if let Some(u) = out.platform_output.accesskit_update {
            nodes = u.nodes.into_iter().map(|(_, n)| n).collect();
        }
    }
    let cards = find(&nodes, Role::Group, "Quick panel")
        .and_then(|n| n.bounds())
        .expect("feature card");
    let done = find(&nodes, Role::Button, "Done")
        .and_then(|n| n.bounds())
        .expect("Done");
    let band = done.y0 - cards.y1;
    let xl = f64::from(displaywise_platform::tokens::space::XL);
    assert!(
        band >= xl - 1.0 && band <= xl + 1.0,
        "the space under the cards is one gap: {band}"
    );
    assert!(
        (f64::from(size[1]) - done.y1 - xl).abs() <= 1.0,
        "the bottom margin is the page margin"
    );
}
#[test]
fn the_switcher_page_has_one_learn_more_link() {
    let mut r = Run::new(config());
    r.ui.page = Page::Switcher;
    let nodes = r.settle();
    let n = nodes
        .iter()
        .filter(|n| n.label() == Some("Learn more"))
        .count();
    assert_eq!(n, 1);
}

#[test]
fn the_theme_and_accent_boxes_have_one_width() {
    let mut r = Run::new(config());
    let nodes = r.settle();
    let w = |label: &str| {
        let b = nodes
            .iter()
            .find(|n| n.label() == Some(label) && n.role() != Role::Label)
            .and_then(|n| n.bounds())
            .unwrap_or_else(|| panic!("{label} box"));
        b.x1 - b.x0
    };
    assert_eq!(w("Theme"), w("Accent colour"));
}

#[test]
fn the_chosen_combo_item_is_primary_text_on_the_soft_accent_with_contrast() {
    use displaywise_platform::contrast::{over, ratio};
    use displaywise_platform::theme::{FixedValues, Preferences};
    use displaywise_platform::tokens::AccentShades;
    // a yellow Windows accent, the case seen on a real screen
    let c = displaywise_platform::raster::Color::rgb;
    let gold = AccentShades {
        accent: c(0xff, 0xb9, 0x00),
        light1: c(0xff, 0xc8, 0x3d),
        light2: c(0xff, 0xd6, 0x6b),
        light3: c(0xff, 0xe4, 0x99),
        dark1: c(0xc7, 0x8e, 0x00),
        dark2: c(0x8f, 0x66, 0x00),
        dark3: c(0x5c, 0x41, 0x00),
    };
    for light in [true, false] {
        for accent in [None, Some(gold)] {
            let theme = Theme::resolve(
                Preferences::default(),
                &FixedValues {
                    light_mode: Some(light),
                    accent,
                    ..FixedValues::default()
                },
            );
            let p = theme.palette;
            let fill = over(p.accent_soft, p.surface_flyout);
            let r = ratio(p.text_primary, fill);
            assert!(r >= 4.5, "light {light} accent {accent:?}: {r}");
        }
    }
    // the open Theme box draws its chosen item in text.primary
    let mut r = Run::new(config());
    r.config.appearance.theme = crate::config::ThemeChoice::Light;
    let nodes = r.settle();
    let b = nodes
        .iter()
        .find(|n| n.label() == Some("Theme") && n.role() != Role::Label)
        .and_then(|n| n.bounds())
        .unwrap();
    r.click(center(b));
    r.settle();
    let want = crate::ui::c32(crate::ui::widgets::theme(&r.ctx).palette.text_primary);
    let colours: Vec<egui::Color32> = LAST_SHAPES.with(|s| {
        s.borrow()
            .iter()
            .filter_map(|shape| match shape {
                egui::Shape::Text(t) if t.galley.text() == "Light" => {
                    t.galley.job.sections.first().map(|s| s.format.color)
                }
                _ => None,
            })
            .collect()
    });
    // the closed box text takes the widget colour when painted (placeholder)
    let listed: Vec<_> = colours
        .iter()
        .filter(|c| **c != egui::Color32::PLACEHOLDER)
        .collect();
    assert!(!listed.is_empty(), "the open list shows Light: {colours:?}");
    assert!(listed.iter().all(|c| **c == want), "{colours:?}");
}

/// Every text of the last frame: the accessible names, values and
/// descriptions, and the painted text.
fn all_text(nodes: &[accesskit::Node]) -> Vec<String> {
    let mut out: Vec<String> = nodes
        .iter()
        .flat_map(|n| [n.label(), n.value(), n.description()])
        .flatten()
        .map(str::to_owned)
        .collect();
    LAST_SHAPES.with(|s| {
        for shape in s.borrow().iter() {
            if let egui::Shape::Text(t) = shape {
                out.push(t.galley.text().to_owned());
            }
        }
    });
    out
}

#[test]
fn group_screens_never_show_a_path_or_the_user_name() {
    use super::model::{has_path, GroupEditor};
    use displaywise_platform::geometry::PxRect;
    use displaywise_platform::WindowInfo;
    let user = std::env::var("USERNAME").unwrap_or_default().to_lowercase();
    // a console window: its title is the full path of its program, with the
    // short form of the user folder
    let console = |id: isize, title: &str| WindowInfo {
        id,
        pid: id as u32,
        title: title.to_owned(),
        exe_path: Some(std::path::PathBuf::from(
            "C:\\Users\\SAMPLE~1\\AppData\\Local\\Temp\\tool.exe",
        )),
        args: Some(Vec::new()),
        frame: PxRect::from_size(40, 40, 900, 700),
        maximized: false,
    };
    let windows = vec![
        console(1, "C:\\Users\\SAMPLE~1\\AppData\\Local\\Temp\\tool.exe"),
        console(2, "\\\\server\\share\\tool.exe - log"),
        console(3, "Administrator: D:/Work/build"),
    ];
    let mut r = Run::new(config());
    r.ui.page = Page::AppGroups;
    let mut texts = all_text(&r.settle());
    r.ui.editor = Some(GroupEditor::new_group(windows));
    for (_, on) in r.ui.editor.as_mut().unwrap().windows.iter_mut() {
        *on = true;
    }
    let nodes = r.settle();
    let shown = all_text(&nodes);
    assert!(
        shown.iter().filter(|t| *t == "tool").count() >= 3,
        "each window is named by its program: {shown:?}"
    );
    texts.extend(shown);
    for t in &texts {
        assert!(!has_path(t), "a path in {t:?}");
        assert!(
            !t.to_lowercase().contains("sample~1"),
            "user folder in {t:?}"
        );
        if !user.is_empty() {
            assert!(!t.to_lowercase().contains(&user), "user name in {t:?}");
        }
    }
    assert!(has_path("C:\\x") && has_path("c:/x") && has_path("\\\\srv\\x"));
    assert!(!has_path("Notes: 3 open") && !has_path("Project notes - Editor"));
}
