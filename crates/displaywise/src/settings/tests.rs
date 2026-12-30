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

struct Run {
    ctx: egui::Context,
    ui: SettingsUi,
    config: Config,
    env: super::Env,
    effects: Vec<Effect>,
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
        }
    }

    fn frame(&mut self, events: Vec<Event>) -> Vec<accesskit::Node> {
        let (ui, config, env) = (&mut self.ui, &mut self.config, &self.env);
        let mut fx = Vec::new();
        let mut out = self.ctx.run_ui(input(events), |root| {
            fx.extend(ui.show(root, config, env));
        });
        out.textures_delta.clear();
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
