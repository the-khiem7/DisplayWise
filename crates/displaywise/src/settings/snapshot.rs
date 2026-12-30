//! Headless pictures of the settings window (`#[ignore]`): every page,
//! dialog and the welcome in light and dark at 100 and 115 percent, drawn by
//! egui and the software renderer of `ui::headless`, never in a window. The
//! states use own sample data; nothing is read from the machine except the
//! system font.
//!
//! `DW_SETTINGS_PNG_DIR=<folder> cargo test -p displaywise --bins settings::snapshot -- --ignored`
//!
//! With `DW_SETTINGS_SKETCH_DIR` set to the folder of the sketch renders, a
//! side-by-side picture (sketch left, build right) is written per sketch
//! state, the build placed where the sketch draws its window.

use super::model::{Env, Feature, GroupEditor, Page};
use super::{Confirm, SettingsUi};
use crate::config::Config;
use crate::groups::launch::EntryResult;
use crate::groups::runner::RunState;
use crate::groups::{DisplayKey, Entry, Group, RelRect, ShowState};
use crate::ui::headless::Renderer;
use crate::ui::widgets::{Severity, Toast};
use crate::ui::{c32, fonts, style};
use displaywise_platform::geometry::PxRect;
use displaywise_platform::theme::Theme;
use displaywise_platform::{DisplayInfo, WindowInfo};
use eframe::egui;
use std::path::{Path, PathBuf};

pub struct Shot {
    pub name: &'static str,
    /// The sketch render name (without theme and scale) to compare with.
    pub sketch: Option<&'static str>,
    pub ui: SettingsUi,
    pub config: Config,
    pub env: Env,
    pub size: [f32; 2],
    /// True for a framed window (the sketch draws a 32 point title bar).
    pub framed: bool,
}

pub fn displays() -> Vec<DisplayInfo> {
    let d = |name: &str, x: i32, primary: bool| DisplayInfo {
        name: name.to_owned(),
        x,
        y: 0,
        width: 1920,
        height: 1080,
        primary,
        work: PxRect::from_size(x, 0, 1920, 1040),
        dpi: 96,
    };
    vec![
        d("\\\\.\\DISPLAY1", 0, true),
        d("\\\\.\\DISPLAY2", 1920, false),
    ]
}

fn entry(exe: &str, display: usize, state: ShowState) -> Entry {
    Entry {
        exe_path: format!("C:\\Apps\\{exe}"),
        args: Vec::new(),
        show_state: state,
        dpi: 96,
        display: DisplayKey {
            name: format!("\\\\.\\DISPLAY{}", display + 1),
            index: display,
            width: 1920,
            height: 1080,
        },
        rect: RelRect {
            x: 40,
            y: 40,
            width: 900,
            height: 700,
        },
    }
}

pub fn sample_groups() -> Vec<Group> {
    vec![
        Group {
            id: 1,
            name: "Code".into(),
            entries: vec![
                entry("editor.exe", 0, ShowState::Normal),
                entry("terminal.exe", 1, ShowState::Maximized),
                entry("notes.exe", 1, ShowState::Normal),
            ],
        },
        Group {
            id: 2,
            name: "Writing".into(),
            entries: vec![
                entry("editor.exe", 0, ShowState::Normal),
                entry("notes.exe", 1, ShowState::Normal),
            ],
        },
    ]
}

pub fn base_env() -> Env {
    Env {
        version: "0.2.0".into(),
        autostart: Some(true),
        displays: displays(),
        config_folder: "%APPDATA%\\DisplayWise".into(),
        screenshot_folder: "Pictures\\DisplayWise".into(),
        ..Env::default()
    }
}

fn run(done: bool) -> RunState {
    RunState {
        group_id: 1,
        group_name: "Code".into(),
        entry_names: vec![
            "editor.exe".into(),
            "terminal.exe".into(),
            "notes.exe".into(),
        ],
        results: if done {
            vec![
                Some(EntryResult::Placed),
                Some(EntryResult::TimedOut),
                Some(EntryResult::Placed),
            ]
        } else {
            vec![Some(EntryResult::Placed), None, None]
        },
        done,
    }
}

fn windows() -> Vec<WindowInfo> {
    let w = |id: isize, title: &str, exe: &str, x: i32| WindowInfo {
        id,
        pid: id as u32,
        title: title.into(),
        exe_path: Some(PathBuf::from(format!("C:\\Apps\\{exe}"))),
        args: Some(Vec::new()),
        frame: PxRect::from_size(x + 40, 40, 900, 700),
        maximized: false,
    };
    vec![
        w(1, "Project notes - Editor", "editor.exe", 0),
        w(2, "Build output - Terminal", "terminal.exe", 1920),
        w(3, "Notes", "notes.exe", 1920),
        w(4, "Inbox - Mail", "mail.exe", 0),
    ]
}

pub fn shots() -> Vec<Shot> {
    let mut config = Config {
        first_run_seen: true,
        groups: sample_groups(),
        ..Config::default()
    };
    config.app_groups.launch_timeout_secs = 10;
    let page = |name, sketch, page: Page, config: &Config, env: Env| {
        let mut ui = SettingsUi::new(config);
        ui.page = page;
        Shot {
            name,
            sketch,
            ui,
            config: config.clone(),
            env,
            size: crate::app::SETTINGS_SIZE,
            framed: true,
        }
    };
    let mut out = vec![
        page("general", Some("03-a"), Page::General, &config, base_env()),
        page(
            "switcher",
            Some("04-b"),
            Page::Switcher,
            &config,
            base_env(),
        ),
        page(
            "cursor-free",
            Some("05-a-free"),
            Page::Cursor,
            &config,
            base_env(),
        ),
    ];
    let mut env = base_env();
    env.cursor.lock_enabled = true;
    env.cursor.locked_display = Some("\\\\.\\DISPLAY1".into());
    let mut c = config.clone();
    c.cursor.shake_sensitivity = 4;
    out.push(page(
        "cursor-locked",
        Some("05-a-locked"),
        Page::Cursor,
        &c,
        env,
    ));
    out.push(page(
        "hotkeys",
        Some("06-a-rest"),
        Page::Hotkeys,
        &config,
        base_env(),
    ));

    // A conflict on the quick panel row and a hotkey Windows refused.
    let mut c = config.clone();
    c.hotkeys.lock_cursor = "Ctrl+Shift+K".into();
    let mut env = base_env();
    env.cursor.hotkey_status = "Ctrl+Shift+K is taken by another program (code 1409)".into();
    let mut shot = page(
        "hotkeys-problems",
        Some("06-a-problems"),
        Page::Hotkeys,
        &c,
        env,
    );
    let others = [("Lock cursor", "Ctrl+Alt+L")];
    let cap = shot.ui.hotkeys.capture(Feature::QuickPanel);
    cap.start();
    cap.key(
        "L",
        crate::ui::widgets::Mods {
            ctrl: true,
            alt: true,
            ..Default::default()
        },
        &others,
    );
    // The conflict stays on the row after capture mode ends.
    cap.capturing = false;
    out.push(shot);
    let mut shot = page(
        "hotkeys-capturing",
        Some("12-a"),
        Page::Hotkeys,
        &config,
        base_env(),
    );
    shot.ui.hotkeys.capture(Feature::QuickPanel).start();
    out.push(shot);

    let mut c = config.clone();
    c.panel.display = "\\\\.\\DISPLAY2".into();
    out.push(page(
        "quick-panel",
        Some("07-a-rest"),
        Page::QuickPanel,
        &c,
        base_env(),
    ));
    let mut env = base_env();
    env.displays.truncate(1);
    out.push(page(
        "quick-panel-missing",
        Some("07-a-missing"),
        Page::QuickPanel,
        &c,
        env,
    ));

    let mut empty = config.clone();
    empty.groups.clear();
    out.push(page(
        "groups-empty",
        Some("08-a-empty"),
        Page::AppGroups,
        &empty,
        base_env(),
    ));
    let mut env = base_env();
    env.run = Some(run(true));
    out.push(page(
        "groups-result",
        Some("08-a-result"),
        Page::AppGroups,
        &config,
        env,
    ));
    let mut env = base_env();
    env.run = Some(run(false));
    out.push(page(
        "groups-running",
        Some("08-a-running"),
        Page::AppGroups,
        &config,
        env,
    ));
    out.push(page(
        "about",
        Some("09-b"),
        Page::About,
        &config,
        base_env(),
    ));

    let mut shot = page(
        "group-editor",
        Some("11-a"),
        Page::AppGroups,
        &config,
        base_env(),
    );
    let mut ed = GroupEditor::new_group(windows());
    ed.name = "Daily".into();
    for w in ed.windows.iter_mut().take(3) {
        w.1 = true;
    }
    shot.ui.editor = Some(ed);
    shot.framed = false;
    out.push(shot);
    let mut shot = page("group-edit", None, Page::AppGroups, &config, base_env());
    shot.ui.editor = Some(GroupEditor::edit(&config.groups[0]));
    out.push(shot);
    let mut shot = page("confirm-delete", None, Page::AppGroups, &config, base_env());
    shot.ui.confirm = Some(Confirm::Delete(1));
    out.push(shot);
    let mut shot = page("confirm-reset", None, Page::General, &config, base_env());
    shot.ui.confirm = Some(Confirm::Reset);
    out.push(shot);
    let mut shot = page("folder-dialog", None, Page::QuickPanel, &config, base_env());
    shot.ui.folder_edit = Some("Shots".into());
    out.push(shot);

    let mut shot = page("toasts", Some("13-a"), Page::General, &config, base_env());
    shot.ui.save_error = Some("The file is read-only.".into());
    for (sev, t, l) in [
        (
            Severity::Success,
            "Cursor locked to display 1",
            "Press Ctrl+Alt+L to release it.",
        ),
        (
            Severity::Warning,
            "Code: 2 of 3 placed",
            "terminal.exe timed out.",
        ),
        (
            Severity::Error,
            "Could not open the folder",
            "The folder was moved.",
        ),
    ] {
        shot.ui.toasts.push(Toast {
            severity: sev,
            title: t.into(),
            line: l.into(),
            action: None,
        });
    }
    out.push(shot);

    let fresh = Config::default();
    let mut env = base_env();
    env.autostart = Some(true);
    out.push(Shot {
        name: "first-run",
        sketch: Some("10-a"),
        ui: SettingsUi::new(&fresh),
        config: fresh,
        env,
        size: super::first_run::SIZE,
        framed: true,
    });
    out
}

pub fn context(theme: &Theme) -> egui::Context {
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::definitions(&fonts::SystemFonts::new()).0);
    style::apply(&ctx, theme);
    ctx
}

/// Renders a shot; returns the picture as RGB rows with its size.
pub fn render(shot: &mut Shot, theme: &Theme, scale: f32) -> (usize, usize, Vec<u8>) {
    let ctx = context(theme);
    let bg = c32(theme.palette.surface_base);
    let mut r = Renderer::default();
    let size = egui::vec2(shot.size[0], shot.size[1]);
    let (ui_state, config, env) = (&mut shot.ui, &mut shot.config, &shot.env);
    let pic = r.render(&ctx, size, scale, bg, 6, |ui| {
        let _ = ui_state.show(ui, config, env);
    });
    let mut rgb = Vec::with_capacity(pic.width * pic.height * 3);
    for y in 0..pic.height {
        for x in 0..pic.width {
            let p = pic.get(x, y);
            rgb.extend_from_slice(&[p[0], p[1], p[2]]);
        }
    }
    (pic.width, pic.height, rgb)
}

fn write_rgb(path: &Path, w: usize, h: usize, rgb: &[u8]) {
    let file = std::fs::File::create(path).expect("create png");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w as u32, h as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()
        .and_then(|mut wr| wr.write_image_data(rgb))
        .expect("write png");
}

fn read_rgb(path: &Path) -> Option<(usize, usize, Vec<u8>)> {
    let decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).ok()?));
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let (w, h) = (info.width as usize, info.height as usize);
    let step = info.color_type.samples();
    let rgb = buf[..w * h * step]
        .chunks(step)
        .flat_map(|c| [c[0], c[1], c[2]])
        .collect();
    Some((w, h, rgb))
}

/// Sketch left, build right. The sketch frames are centred above a 29 pixel
/// caption line; the build goes where the sketch draws its window (below a 32
/// point title bar for framed windows).
fn side_by_side(
    sketch: &(usize, usize, Vec<u8>),
    build: &(usize, usize, Vec<u8>),
    framed: bool,
    scale: f32,
) -> (usize, usize, Vec<u8>) {
    let (sw, sh, srgb) = sketch;
    let (bw, bh, brgb) = build;
    let gap = 16;
    let w = sw * 2 + gap;
    let h = (*sh).max(*bh);
    let mut out = vec![255u8; w * h * 3];
    let bg = [
        srgb[3 * (6 * sw + 6)],
        srgb[3 * (6 * sw + 6) + 1],
        srgb[3 * (6 * sw + 6) + 2],
    ];
    for y in 0..h {
        for x in 0..*sw {
            let d2 = 3 * (y * w + sw + gap + x);
            out[d2..d2 + 3].copy_from_slice(&bg);
            if y < *sh {
                let s = 3 * (y * sw + x);
                let d = 3 * (y * w + x);
                out[d..d + 3].copy_from_slice(&srgb[s..s + 3]);
            }
        }
    }
    let bar = if framed { 32.0 * scale } else { 0.0 };
    let cx = *sw as f32 / 2.0;
    let cy = (*sh as f32 - 29.0) / 2.0 + bar / 2.0;
    let ox = (cx - *bw as f32 / 2.0).round() as i64;
    let oy = (cy - *bh as f32 / 2.0).round() as i64;
    for y in 0..*bh {
        for x in 0..*bw {
            let (tx, ty) = (ox + x as i64, oy + y as i64);
            if tx < 0 || ty < 0 || tx >= *sw as i64 || ty >= h as i64 {
                continue;
            }
            let s = 3 * (y * bw + x);
            let d = 3 * (ty as usize * w + sw + gap + tx as usize);
            out[d..d + 3].copy_from_slice(&brgb[s..s + 3]);
        }
    }
    (w, h, out)
}

#[test]
#[ignore = "writes PNG files; set DW_SETTINGS_PNG_DIR"]
fn p14_settings_pictures() {
    let Some(dir) = std::env::var_os("DW_SETTINGS_PNG_DIR").map(PathBuf::from) else {
        eprintln!("DW_SETTINGS_PNG_DIR is not set; nothing written");
        return;
    };
    std::fs::create_dir_all(&dir).expect("output folder");
    let config = Config {
        first_run_seen: true,
        groups: sample_groups(),
        ..Config::default()
    };
    let shot = |name, ui: SettingsUi, config: &Config, env: Env| Shot {
        name,
        sketch: None,
        ui,
        config: config.clone(),
        env,
        size: crate::app::SETTINGS_SIZE,
        framed: true,
    };
    let mut shots = Vec::new();
    // the editor with no window to save: the empty state with Refresh
    let mut ui = SettingsUi::new(&config);
    ui.page = Page::AppGroups;
    ui.editor = Some(GroupEditor::new_group(Vec::new()));
    shots.push(shot("editor-no-windows", ui, &config, base_env()));
    // an edited group whose third app sits on a display that is gone
    let mut gone = config.clone();
    gone.groups[0].entries[2].display.name = "\\\\.\\DISPLAY3".into();
    gone.groups[0].entries[2].display.index = 2;
    let mut ui = SettingsUi::new(&gone);
    ui.page = Page::AppGroups;
    ui.editor = Some(GroupEditor::edit(&gone.groups[0]));
    shots.push(shot("editor-missing-display", ui, &gone, base_env()));
    // the quick panel page with its Identify displays link
    let mut ui = SettingsUi::new(&config);
    ui.page = Page::QuickPanel;
    shots.push(shot("quick-panel-identify", ui, &config, base_env()));
    let mut written = 0;
    for (theme_name, theme) in [("light", Theme::LIGHT), ("dark", Theme::DARK)] {
        for (pct, scale) in [(100u32, 1.0f32), (115, 1.15)] {
            for s in shots.iter_mut() {
                let pic = render(s, &theme, scale);
                let name = format!("v02-p14-{}-{theme_name}-{pct}.png", s.name);
                write_rgb(&dir.join(name), pic.0, pic.1, &pic.2);
                written += 1;
            }
        }
    }
    eprintln!("{written} pictures written");
}

#[test]
#[ignore = "writes PNG files; set DW_SETTINGS_PNG_DIR"]
fn settings_pictures() {
    let Some(dir) = std::env::var_os("DW_SETTINGS_PNG_DIR").map(PathBuf::from) else {
        eprintln!("DW_SETTINGS_PNG_DIR is not set; nothing written");
        return;
    };
    let sketches = std::env::var_os("DW_SETTINGS_SKETCH_DIR").map(PathBuf::from);
    std::fs::create_dir_all(&dir).expect("output folder");
    let mut written = 0;
    for (theme_name, theme) in [("light", Theme::LIGHT), ("dark", Theme::DARK)] {
        for (pct, scale) in [(100u32, 1.0f32), (115, 1.15)] {
            let only = std::env::var("DW_SETTINGS_ONLY").ok();
            for mut shot in shots() {
                if only
                    .as_deref()
                    .is_some_and(|o| !o.split(',').any(|n| n == shot.name))
                {
                    continue;
                }
                let pic = render(&mut shot, &theme, scale);
                let name = format!("v02-p13-{}-{theme_name}-{pct}.png", shot.name);
                write_rgb(&dir.join(name), pic.0, pic.1, &pic.2);
                written += 1;
                if let (Some(sk), Some(sketch)) = (&sketches, shot.sketch) {
                    if let Some(s) = read_rgb(&sk.join(format!("{sketch}-{theme_name}-{pct}.png")))
                    {
                        let (w, h, out) = side_by_side(&s, &pic, shot.framed, scale);
                        let name = format!("v02-p13-compare-{}-{theme_name}-{pct}.png", shot.name);
                        write_rgb(&dir.join(name), w, h, &out);
                        written += 1;
                    }
                }
            }
        }
    }
    eprintln!("{written} pictures written");
}
