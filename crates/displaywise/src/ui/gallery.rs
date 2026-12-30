//! Every component in its states on one page, for the gallery window and the
//! gallery pictures. Uses only own text, no personal data.

use super::widgets::{
    self, Button, HotkeyCapture, Segment, Severity, Tile, TileKind, TileState, Toast,
};
use displaywise_platform::tokens::{size, space};
use eframe::egui::{self, RichText, Ui};

/// The state the gallery keeps between frames.
pub struct GalleryState {
    pub nav: usize,
    pub toggle_on: bool,
    pub toggle_off: bool,
    pub mode: Option<usize>,
    pub capture: HotkeyCapture,
    pub capture_conflict: HotkeyCapture,
    pub text: String,
    pub text_bad: String,
    pub show_dialog: bool,
}

impl Default for GalleryState {
    fn default() -> Self {
        let mut conflict = HotkeyCapture::new("Ctrl+Alt+L");
        conflict.start();
        conflict.key(
            "P",
            widgets::Mods {
                ctrl: true,
                alt: true,
                ..Default::default()
            },
            &OTHERS,
        );
        Self {
            nav: 1,
            toggle_on: true,
            toggle_off: false,
            mode: Some(2),
            capture: HotkeyCapture::new("Ctrl+Alt+P"),
            capture_conflict: conflict,
            text: "Pictures".into(),
            text_bad: "Work::".into(),
            show_dialog: false,
        }
    }
}

const OTHERS: [(&str, &str); 1] = [("Quick panel", "Ctrl+Alt+P")];

pub const MODES: [Segment; 4] = [
    Segment {
        icon: Some("mode-pc-only"),
        label: "PC only",
    },
    Segment {
        icon: Some("mode-duplicate"),
        label: "Duplicate",
    },
    Segment {
        icon: Some("mode-extend"),
        label: "Extend",
    },
    Segment {
        icon: Some("mode-second-only"),
        label: "Second only",
    },
];

fn heading(ui: &mut Ui, text: &str) {
    ui.add_space(space::SM);
    ui.label(
        RichText::new(text).text_style(egui::TextStyle::Name(super::style::text::SUBTITLE.into())),
    );
}

/// Draws the gallery.
pub fn show(ui: &mut Ui, s: &mut GalleryState) {
    ui.label(RichText::new("Components").text_style(egui::TextStyle::Heading));
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(size::NAV_WIDTH);
            heading(ui, "Navigation");
            let items = [
                ("general", "General"),
                ("layout", "Window switcher"),
                ("cursor-lock", "Cursor"),
                ("keyboard", "Hotkeys"),
                ("app-group", "App groups"),
                ("info", "About"),
            ];
            widgets::nav(ui, &items, &mut s.nav, size::NAV_WIDTH);
            heading(ui, "Buttons");
            ui.horizontal(|ui| {
                Button::primary("Save").show(ui);
                Button::secondary("Cancel").show(ui);
            });
            ui.horizontal(|ui| {
                Button::primary("Saving").busy(true).show(ui);
                Button::secondary("Off").enabled(false).show(ui);
            });
            ui.horizontal(|ui| {
                Button::subtle("Open folder").with_icon("folder").show(ui);
                Button::icon("settings", "Settings").show(ui);
                Button::icon("delete", "Delete group").compact().show(ui);
            });
            heading(ui, "Progress");
            ui.horizontal(|ui| {
                widgets::progress_ring(ui, size::PROGRESS_SM, Some(0.6), "Placing windows");
                widgets::progress_ring(ui, size::PROGRESS_LG, Some(0.3), "Launching");
            });
        });
        ui.add_space(space::XL);
        ui.vertical(|ui| {
            ui.set_width(size::PAGE_MAX * 0.75);
            heading(ui, "Card and settings rows");
            widgets::card(ui, "Window switcher", |ui| {
                widgets::settings_row(
                    ui,
                    Some("layout"),
                    "Layout panel",
                    "Show the panel while dragging a window",
                    true,
                    |ui| widgets::toggle(ui, &mut s.toggle_on, "Layout panel", true),
                );
                widgets::divider(ui);
                widgets::settings_row(
                    ui,
                    Some("cursor-shake"),
                    "Shake to locate",
                    "",
                    true,
                    |ui| widgets::toggle(ui, &mut s.toggle_off, "Shake to locate", true),
                );
                widgets::divider(ui);
                widgets::settings_row(
                    ui,
                    None,
                    "Start with Windows",
                    "Needs a person to turn it on",
                    false,
                    |ui| {
                        let mut v = false;
                        widgets::toggle(ui, &mut v, "Start with Windows", false)
                    },
                );
            });
            heading(ui, "Segmented control");
            widgets::segmented(
                ui,
                "Display mode",
                &mut s.mode,
                &MODES,
                size::PANEL_WIDTH - 2.0 * space::MD,
                true,
                true,
            );
            heading(ui, "Hotkey capture");
            widgets::settings_row(ui, Some("keyboard"), "Quick panel", "", true, |ui| {
                widgets::hotkey_capture(ui, &mut s.capture, "Quick panel", &[], true).0
            });
            widgets::hotkey_capture(ui, &mut s.capture_conflict, "Cursor lock", &OTHERS, true);
            heading(ui, "Text box");
            widgets::text_box(ui, &mut s.text, "Screenshot folder", "Folder", None, 280.0);
            widgets::text_box(
                ui,
                &mut s.text_bad,
                "Group name",
                "Name",
                Some("A name cannot contain : or ::"),
                280.0,
            );
        });
    });
    ui.add_space(space::LG);
    heading(ui, "Tiles");
    let w = (size::PANEL_WIDTH - 2.0 * space::MD - 2.0 * space::SM) / 3.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = space::SM;
        tile(
            ui,
            "show-desktop",
            None,
            "Desktop",
            "",
            TileKind::Action,
            TileState::Ready,
            w,
        );
        tile(
            ui,
            "mic-off",
            Some("mic-off-filled"),
            "Microphone",
            "Muted",
            TileKind::Toggle(true),
            TileState::Ready,
            w,
        );
        tile(
            ui,
            "cursor-lock",
            Some("cursor-lock-filled"),
            "Cursor lock",
            "Off",
            TileKind::Toggle(false),
            TileState::Ready,
            w,
        );
        tile(
            ui,
            "record",
            None,
            "Record",
            "",
            TileKind::Action,
            TileState::Busy,
            w,
        );
        tile(
            ui,
            "mic",
            None,
            "Microphone",
            "",
            TileKind::Toggle(false),
            TileState::Unavailable("No microphone".into()),
            w,
        );
        tile(
            ui,
            "screenshot",
            None,
            "Screenshot",
            "",
            TileKind::Action,
            TileState::Disabled,
            w,
        );
    });
    ui.add_space(space::LG);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(size::PAGE_MAX * 0.6);
            heading(ui, "List rows");
            widgets::list_row(ui, Some("app-group"), "Code", "3 apps", false, true, |ui| {
                Button::icon("launch", "Launch Code").compact().show(ui);
                Button::icon("edit", "Edit Code").compact().show(ui);
            });
            widgets::list_row(
                ui,
                Some("app-group"),
                "Writing",
                "2 apps",
                true,
                true,
                |_| {},
            );
            widgets::list_row(
                ui,
                Some("window"),
                "Notes",
                "Display 2 not connected",
                false,
                false,
                |_| {},
            );
            heading(ui, "Info bars");
            for (sev, title, msg) in [
                (
                    Severity::Info,
                    "Snap layouts bar",
                    "Windows may show its own bar during a drag.",
                ),
                (Severity::Success, "Group placed", "3 of 3 windows placed."),
                (
                    Severity::Warning,
                    "Display missing",
                    "Using the primary display.",
                ),
                (
                    Severity::Error,
                    "Hotkey refused",
                    "Another program holds Ctrl+Alt+P.",
                ),
            ] {
                widgets::info_bar(
                    ui,
                    sev,
                    title,
                    msg,
                    (sev == Severity::Info).then_some("Open"),
                    true,
                );
                ui.add_space(space::XS);
            }
        });
        ui.add_space(space::XL);
        ui.vertical(|ui| {
            heading(ui, "Empty state");
            widgets::card(ui, "App groups", |ui| {
                ui.set_width(size::PANEL_WIDTH);
                widgets::empty_state(
                    ui,
                    "app-group",
                    "No app groups yet",
                    "Save the windows you use together.",
                    Some("New group"),
                );
            });
            heading(ui, "Toast");
            widgets::toast(
                ui,
                &Toast {
                    severity: Severity::Success,
                    title: "Cursor locked".into(),
                    line: "Display 1. Ctrl+Alt+L releases it.".into(),
                    action: None,
                },
            );
        });
    });
    if s.show_dialog {
        let r = widgets::dialog(
            ui.ctx(),
            "gallery-dialog",
            "Delete Code?",
            false,
            "Delete",
            "Cancel",
            false,
            |ui| {
                ui.label("The group and its 3 apps are removed. The apps stay installed.");
            },
        );
        if r != widgets::DialogResult::Open {
            s.show_dialog = false;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn tile(
    ui: &mut Ui,
    icon: &'static str,
    on: Option<&'static str>,
    label: &str,
    caption: &str,
    kind: TileKind,
    state: TileState,
    w: f32,
) {
    Tile {
        icon,
        icon_on: on,
        label: label.into(),
        caption: caption.into(),
        kind,
        state,
    }
    .show(ui, w);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::{fonts, headless::Renderer, style};
    use displaywise_platform::theme::Theme;
    use eframe::egui::{accesskit, Event, Key, Modifiers, RawInput, Role};

    fn ctx(theme: &Theme) -> egui::Context {
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts::definitions(&fonts::SystemFonts::new()).0);
        style::apply(&ctx, theme);
        ctx
    }

    fn input(events: Vec<Event>) -> RawInput {
        RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1400.0, 1300.0),
            )),
            events,
            ..Default::default()
        }
    }

    fn step(c: &egui::Context, events: Vec<Event>, f: impl FnMut(&mut Ui)) {
        c.run_ui(input(events), f).textures_delta.clear();
    }

    fn key(k: Key) -> Event {
        Event::Key {
            key: k,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }
    }

    fn nodes(ctx: &egui::Context, run: &mut dyn FnMut(&mut Ui)) -> Vec<accesskit::Node> {
        ctx.enable_accesskit();
        let mut last = Vec::new();
        for _ in 0..3 {
            let mut out = ctx.run_ui(input(vec![]), &mut *run);
            out.textures_delta.clear();
            if let Some(update) = out.platform_output.accesskit_update {
                last = update.nodes.into_iter().map(|(_, n)| n).collect();
            }
        }
        last
    }

    fn find<'a>(nodes: &'a [accesskit::Node], role: Role, label: &str) -> &'a accesskit::Node {
        nodes
            .iter()
            .find(|n| n.role() == role && n.label() == Some(label))
            .unwrap_or_else(|| panic!("no {role:?} named {label}"))
    }

    #[test]
    fn every_component_has_a_role_and_a_name() {
        let c = ctx(&Theme::LIGHT);
        let mut s = GalleryState::default();
        let all = nodes(&c, &mut |ui| show(ui, &mut s));
        let sw = find(&all, Role::Switch, "Layout panel");
        assert_eq!(sw.toggled(), Some(accesskit::Toggled::True));
        assert_eq!(
            sw.description(),
            Some("Show the panel while dragging a window")
        );
        assert_eq!(
            find(&all, Role::Switch, "Shake to locate").toggled(),
            Some(accesskit::Toggled::False)
        );
        assert!(find(&all, Role::Switch, "Start with Windows").is_disabled());
        find(&all, Role::RadioGroup, "Display mode");
        assert!(find(&all, Role::RadioButton, "Extend").is_selected() == Some(true));
        assert!(find(&all, Role::Tab, "Window switcher").is_selected() == Some(true));
        find(&all, Role::TabList, "Settings pages");
        let hk = find(&all, Role::Button, "Quick panel");
        assert_eq!(hk.description(), Some("Ctrl+Alt+P"));
        find(&all, Role::Button, "Change hotkey for Cursor lock");
        assert!(all.iter().any(|n| n.role() == Role::Label
            && n.value() == Some("Ctrl+Alt+P is already used by Quick panel")));
        let alert = all
            .iter()
            .find(|n| n.role() == Role::Alert)
            .expect("error info bar");
        assert_eq!(
            alert.label(),
            Some("Hotkey refused. Another program holds Ctrl+Alt+P.")
        );
        assert!(all
            .iter()
            .any(|n| n.role() == Role::Status && n.live() == Some(accesskit::Live::Polite)));
        let mic = all
            .iter()
            .find(|n| n.label() == Some("Microphone") && n.description() == Some("Muted"))
            .expect("mic tile");
        assert_eq!(mic.toggled(), Some(accesskit::Toggled::True));
        assert_eq!(mic.description(), Some("Muted"));
        assert!(all.iter().any(|n| n.role() == Role::Button
            && n.label() == Some("Microphone")
            && n.description() == Some("No microphone")
            && n.is_disabled()));
        find(&all, Role::ListItem, "Code");
        let launch = find(&all, Role::Button, "Launch Code");
        assert_eq!(
            launch.description(),
            Some("Launch Code"),
            "icon-only buttons have a tooltip"
        );
        find(&all, Role::ProgressIndicator, "Launching");
        find(&all, Role::Group, "Window switcher");
        find(
            &all,
            Role::Group,
            "No app groups yet. Save the windows you use together.",
        );
        find(&all, Role::Button, "New group");
        assert_eq!(
            find(&all, Role::TextInput, "Screenshot folder").role(),
            Role::TextInput
        );
    }

    #[test]
    fn the_dialog_is_a_named_modal_and_esc_is_the_secondary_action() {
        let c = ctx(&Theme::DARK);
        let mut s = GalleryState {
            show_dialog: true,
            ..Default::default()
        };
        let all = nodes(&c, &mut |ui| show(ui, &mut s));
        let d = find(&all, Role::Dialog, "Delete Code?");
        assert!(d.is_modal());
        find(&all, Role::Button, "Delete");
        assert!(s.show_dialog);
        for _ in 0..2 {
            step(&c, vec![key(Key::Escape)], |ui| show(ui, &mut s));
        }
        assert!(!s.show_dialog, "Esc closes the dialog");
    }

    #[test]
    fn tab_then_space_toggles_and_arrows_move_the_segment() {
        let c = ctx(&Theme::LIGHT);
        let mut on = false;
        let mut mode = Some(0);
        let frame =
            |c: &egui::Context, events: Vec<Event>, on: &mut bool, mode: &mut Option<usize>| {
                step(c, events, |ui| {
                    widgets::toggle(ui, on, "Lock", true);
                    widgets::segmented(ui, "Display mode", mode, &MODES, 360.0, true, true);
                });
            };
        frame(&c, vec![], &mut on, &mut mode);
        frame(&c, vec![key(Key::Tab)], &mut on, &mut mode);
        frame(&c, vec![key(Key::Space)], &mut on, &mut mode);
        assert!(on, "Space toggles the focused switch");
        frame(&c, vec![key(Key::Tab)], &mut on, &mut mode);
        frame(&c, vec![key(Key::ArrowRight)], &mut on, &mut mode);
        assert_eq!(mode, Some(1));
        frame(&c, vec![key(Key::End)], &mut on, &mut mode);
        assert_eq!(mode, Some(3));
        assert!(widgets::keyboard_mode(&c));
    }

    #[test]
    fn the_capture_control_records_a_key_after_a_click() {
        let c = ctx(&Theme::LIGHT);
        let mut cap = widgets::HotkeyCapture::new("Ctrl+Alt+P");
        let others = [("Cursor lock", "Ctrl+Alt+L")];
        let mut events_seen = Vec::new();
        let run = |c: &egui::Context, events: Vec<Event>, cap: &mut widgets::HotkeyCapture| {
            let mut ev = widgets::CaptureEvent::None;
            step(c, events, |ui| {
                ev = widgets::hotkey_capture(ui, cap, "Quick panel", &others, true).1;
            });
            ev
        };
        run(&c, vec![], &mut cap);
        let at = egui::pos2(20.0, 16.0);
        run(&c, vec![Event::PointerMoved(at)], &mut cap);
        run(
            &c,
            vec![Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            }],
            &mut cap,
        );
        run(
            &c,
            vec![Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            }],
            &mut cap,
        );
        assert!(cap.capturing);
        let ctrl_alt = Modifiers {
            ctrl: true,
            alt: true,
            ..Modifiers::NONE
        };
        let press = |k| Event::Key {
            key: k,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: ctrl_alt,
        };
        events_seen.push(run(&c, vec![press(Key::L)], &mut cap));
        assert_eq!(events_seen[0], widgets::CaptureEvent::Rejected);
        assert!(
            cap.capturing,
            "Tab and keys stay in the control while capturing"
        );
        events_seen.push(run(&c, vec![press(Key::K)], &mut cap));
        assert_eq!(
            events_seen[1],
            widgets::CaptureEvent::Changed("Ctrl+Alt+K".into())
        );
    }

    #[test]
    fn the_gallery_renders_without_a_window_in_both_themes() {
        for (theme, scale) in [(Theme::LIGHT, 1.0), (Theme::DARK, 1.15)] {
            let c = ctx(&theme);
            let mut s = GalleryState::default();
            let bg = c32(theme.palette.surface_layer);
            let pic =
                Renderer::default().render(&c, egui::vec2(1000.0, 1250.0), scale, bg, 3, |ui| {
                    show(ui, &mut s)
                });
            assert_eq!(pic.width, (1000.0 * scale).round() as usize);
            let accent = theme.palette.accent_default;
            let lit = (0..pic.height)
                .flat_map(|y| (0..pic.width).map(move |x| (x, y)))
                .filter(|&(x, y)| {
                    let p = pic.get(x, y);
                    (p[0] as i32 - accent.r as i32).abs() < 3
                        && (p[1] as i32 - accent.g as i32).abs() < 3
                        && (p[2] as i32 - accent.b as i32).abs() < 3
                })
                .count();
            assert!(lit > 4000, "accent fills are painted: {lit}");
            let p = pic.get(pic.width - 2, pic.height - 2);
            assert_eq!([p[0], p[1], p[2]], [bg.r(), bg.g(), bg.b()]);
        }
    }

    use super::super::c32;
}
