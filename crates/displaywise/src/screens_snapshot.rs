//! Headless pictures of the native screens of v0.2.0 that live outside the
//! settings window (Windows only, `#[ignore]`): the toast stack, an error
//! toast with its close button hovered, the identify badges on two displays,
//! and a model picture of the tray menu. Drawn with the real renderers, the
//! system font and the icon set onto a canvas, never in a window.
//!
//! `DW_SCREENS_PNG_DIR=<folder> cargo test -p displaywise --bins screens_snapshot -- --ignored`
//!
//! With `DW_SCREENS_SKETCH_DIR` set to the folder of the sketch renders, a
//! side-by-side picture (sketch left, build right) is written for the toasts
//! and the tray menu, the build placed where the sketch draws it.
//!
//! The tray menu is drawn by the system at run time. Its picture here is
//! drawn from the menu model with Windows 11 menu metrics, so it checks the
//! order, labels, hotkeys, icons and states, not the system's own drawing.

use crate::groups::launch::EntryResult;
use crate::groups::runner::RunState;
use crate::notify;
use crate::tray_menu::{entries, Entry, TrayState};
use displaywise_platform::geometry::PxRect;
use displaywise_platform::overlay::{text_line, text_mask};
use displaywise_platform::panel_render::{self, badge_surface, render_badge};
use displaywise_platform::raster::{Canvas, Mask, RectF};
use displaywise_platform::switcher_panel::badge_rect;
use displaywise_platform::theme::Theme;
use displaywise_platform::toast::{card_layout, stack_rects, Part, ToastSpec};
use displaywise_platform::toast_draw::{render_stack, CardDraw};
use displaywise_platform::tokens::{radius, typography};
use displaywise_platform::{icons, DisplayInfo};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

fn text(t: &str, px: i32, weight: u16) -> Mask {
    text_line(t, px, weight)
}

fn icon(name: &str, px: u32) -> Option<Mask> {
    icons::rasterize(name, px)
}

fn px(v: f32, scale: f32) -> i32 {
    (v * scale).round() as i32
}

fn displays() -> Vec<DisplayInfo> {
    let d = |name: &str, x: i32, primary: bool| DisplayInfo {
        name: name.into(),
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

/// The three toasts of the sketch, made by the real toast functions.
fn sketch_toasts() -> Vec<ToastSpec> {
    let run = RunState {
        group_id: 1,
        group_name: "Code".into(),
        entry_names: vec![
            "editor.exe".into(),
            "terminal.exe".into(),
            "notes.exe".into(),
        ],
        results: vec![
            Some(EntryResult::Placed),
            Some(EntryResult::TimedOut),
            Some(EntryResult::Placed),
        ],
        done: true,
    };
    vec![
        notify::lock_toast(&displays(), "\\\\.\\DISPLAY1", "Ctrl+Alt+L"),
        notify::group_toast(&run),
        notify::screenshot_toast(
            &PathBuf::from("Pictures")
                .join("DisplayWise")
                .join("DisplayWise-2026-03-14-104210.png"),
        ),
    ]
}

/// Cards for specs laid out in a work area, with an optional hover.
fn cards(
    specs: &[ToastSpec],
    work: PxRect,
    dpi: u32,
    hover: Option<(usize, Part)>,
) -> Vec<CardDraw> {
    let label_px = |s: &ToastSpec| {
        s.action.as_ref().map_or(0, |(l, _)| {
            let size =
                displaywise_platform::geometry::logical_to_physical(typography::BODY.size, dpi);
            text(l, size, typography::BODY.weight).width as i32
        })
    };
    let layouts: Vec<_> = specs
        .iter()
        .map(|s| card_layout(s, dpi, label_px(s)))
        .collect();
    let heights: Vec<i32> = layouts.iter().map(|l| l.height).collect();
    let rects = stack_rects(&heights, work, dpi, None);
    specs
        .iter()
        .zip(layouts)
        .zip(rects)
        .enumerate()
        .map(|(i, ((spec, layout), rect))| {
            let h = hover.filter(|(at, _)| *at == i).map(|(_, p)| p);
            CardDraw {
                spec: spec.clone(),
                layout,
                rect,
                opacity: 1.0,
                offset: 0.0,
                hover: h,
                pressed: None,
            }
        })
        .collect()
}

/// A premultiplied canvas over an RGB picture at (x, y).
fn blit(dst: &mut Pic, c: &Canvas, x: i32, y: i32) {
    for cy in 0..c.height {
        for cx in 0..c.width {
            let (tx, ty) = (x + cx as i32, y + cy as i32);
            if tx < 0 || ty < 0 || tx as usize >= dst.w || ty as usize >= dst.h {
                continue;
            }
            let p = c.pixels[cy * c.width + cx];
            let a = (p >> 24) & 255;
            let i = 3 * (ty as usize * dst.w + tx as usize);
            for (k, shift) in [16u32, 8, 0].into_iter().enumerate() {
                let s = (p >> shift) & 255;
                let d = dst.rgb[i + k] as u32;
                dst.rgb[i + k] = (s + (d * (255 - a) + 127) / 255).min(255) as u8;
            }
        }
    }
}

struct Pic {
    w: usize,
    h: usize,
    rgb: Vec<u8>,
}

impl Pic {
    fn new(w: usize, h: usize, bg: [u8; 3]) -> Pic {
        Pic {
            w,
            h,
            rgb: bg.repeat(w * h),
        }
    }

    fn at(&self, x: usize, y: usize) -> [u8; 3] {
        let i = 3 * (y * self.w + x);
        [self.rgb[i], self.rgb[i + 1], self.rgb[i + 2]]
    }

    fn fill(&mut self, r: PxRect, c: [u8; 3]) {
        for y in r.top.max(0)..r.bottom.min(self.h as i32) {
            for x in r.left.max(0)..r.right.min(self.w as i32) {
                let i = 3 * (y as usize * self.w + x as usize);
                self.rgb[i..i + 3].copy_from_slice(&c);
            }
        }
    }

    fn write(&self, path: &Path) {
        let file = std::fs::File::create(path).expect("create png");
        let mut enc =
            png::Encoder::new(std::io::BufWriter::new(file), self.w as u32, self.h as u32);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()
            .and_then(|mut wr| wr.write_image_data(&self.rgb))
            .expect("write png");
    }

    fn read(path: &Path) -> Option<Pic> {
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
        Some(Pic { w, h, rgb })
    }

    /// This picture left, `right` beside it.
    fn beside(&self, right: &Pic) -> Pic {
        let gap = 16;
        let mut out = Pic::new(self.w + gap + right.w, self.h.max(right.h), [255, 255, 255]);
        for (src, ox) in [(self, 0usize), (right, self.w + gap)] {
            for y in 0..src.h {
                let s = 3 * y * src.w;
                let d = 3 * (y * out.w + ox);
                out.rgb[d..d + 3 * src.w].copy_from_slice(&src.rgb[s..s + 3 * src.w]);
            }
        }
        out
    }
}

/// The desk of a sketch frame: 640 points wide starting 40 points in, the
/// taskbar (`size.row`) at its bottom; returns (desk, work area) in pixels.
fn sketch_desk(scale: f32, desk_h: f32) -> (PxRect, PxRect) {
    let desk = PxRect {
        left: px(40.0, scale),
        top: px(40.0, scale),
        right: px(680.0, scale),
        bottom: px(40.0 + desk_h, scale),
    };
    let work = PxRect {
        bottom: desk.bottom - px(48.0, scale),
        ..desk
    };
    (desk, work)
}

/// The build placed on a copy of the sketch frame whose desk is cleared to
/// one desk colour, so build and sketch share the frame.
fn on_sketch_frame(sketch: &Pic, desk: PxRect, work: PxRect, draw: impl FnOnce(&mut Pic)) -> Pic {
    let mut p = Pic {
        w: sketch.w,
        h: sketch.h,
        rgb: sketch.rgb.clone(),
    };
    let desk_c = sketch.at((desk.left + 8) as usize, (desk.top + 8) as usize);
    p.fill(
        PxRect {
            bottom: work.bottom,
            ..desk
        },
        desk_c,
    );
    draw(&mut p);
    p
}

fn toast_pictures(dir: &Path, sketches: Option<&Path>, report: &mut String) -> usize {
    let mut written = 0;
    for (pct, dpi) in [(100u32, 96u32), (115, 110)] {
        let scale = dpi as f32 / 96.0;
        for (name, theme, bg) in [
            ("light", Theme::LIGHT, [0xe9, 0xeb, 0xef]),
            ("dark", Theme::DARK, [0x0d, 0x0e, 0x11]),
        ] {
            // the stack alone, in the corner of a 400 by 420 point work area
            let work = PxRect::from_size(0, 0, px(400.0, scale) as u32, px(420.0, scale) as u32);
            let cs = cards(&sketch_toasts(), work, dpi, None);
            if pct == 100 && name == "light" {
                for c in &cs {
                    let _ = writeln!(
                        report,
                        "toast {:?}: card {} x {} pt, close at {}, {}, action {:?}",
                        c.spec.title,
                        c.layout.width,
                        c.layout.height,
                        c.layout.close.left,
                        c.layout.close.top,
                        c.layout
                            .action
                            .map(|a| (a.left, a.top, a.width(), a.height()))
                    );
                }
            }
            let (canvas, surface) = render_stack(&cs, &theme, dpi, &text, &icon).expect("cards");
            let mut pic = Pic::new(work.width() as usize, work.height() as usize, bg);
            blit(&mut pic, &canvas, surface.left, surface.top);
            pic.write(&dir.join(format!("v02-p14-toasts-{name}-{pct}.png")));
            written += 1;

            // an error toast that stays, its close button under the pointer
            let err =
                notify::error_toast("Could not launch the group", "The group no longer exists.");
            let work = PxRect::from_size(0, 0, px(400.0, scale) as u32, px(120.0, scale) as u32);
            let cs = cards(&[err], work, dpi, Some((0, Part::Close)));
            let (canvas, surface) = render_stack(&cs, &theme, dpi, &text, &icon).expect("card");
            let mut pic = Pic::new(work.width() as usize, work.height() as usize, bg);
            blit(&mut pic, &canvas, surface.left, surface.top);
            pic.write(&dir.join(format!("v02-p14-toast-error-hover-{name}-{pct}.png")));
            written += 1;

            if let Some(sk) = sketches {
                if let Some(s) = Pic::read(&sk.join(format!("13-a-{name}-{pct}.png"))) {
                    let (desk, work) = sketch_desk(scale, 520.0);
                    let cs = cards(&sketch_toasts(), work, dpi, None);
                    let build = on_sketch_frame(&s, desk, work, |p| {
                        if let Some((c, r)) = render_stack(&cs, &theme, dpi, &text, &icon) {
                            blit(p, &c, r.left, r.top);
                        }
                    });
                    s.beside(&build)
                        .write(&dir.join(format!("v02-p14-compare-toasts-{name}-{pct}.png")));
                    written += 1;
                }
            }
        }
    }
    written
}

fn identify_pictures(dir: &Path) -> usize {
    let mut written = 0;
    for (pct, dpi) in [(100u32, 96u32), (115, 110)] {
        let scale = dpi as f32 / 96.0;
        for (name, theme, bg, desk) in [
            (
                "light",
                Theme::LIGHT,
                [0xff, 0xff, 0xff],
                [0xdc, 0xe1, 0xe8],
            ),
            ("dark", Theme::DARK, [0x0d, 0x0e, 0x11], [0x1f, 0x23, 0x2a]),
        ] {
            // two displays drawn small side by side, each with its badge
            let (w, h) = (px(400.0, scale), px(240.0, scale));
            let gap = px(16.0, scale);
            let mut pic = Pic::new((2 * w + 3 * gap) as usize, (h + 2 * gap) as usize, bg);
            let t = panel_render::Theme::for_theme(&theme);
            for i in 0..2 {
                let left = gap + i * (w + gap);
                let monitor = PxRect::from_size(left, gap, w as u32, h as u32);
                pic.fill(monitor, desk);
                let area = displaywise_platform::switcher_panel::DisplayArea {
                    number: i as u32 + 1,
                    monitor,
                    work: monitor,
                    dpi,
                };
                let badge = badge_rect(&area);
                let c = render_badge(area.number, false, dpi, &t, &text_mask);
                let s = badge_surface(badge, dpi);
                blit(&mut pic, &c, s.left, s.top);
            }
            pic.write(&dir.join(format!("v02-p14-identify-{name}-{pct}.png")));
            written += 1;
        }
    }
    written
}

/// Draws the menu model with Windows 11 menu metrics: 4 point padding,
/// 32 point rows, 9 point separators, `radius.lg` corners, the icon 12
/// points in, the label at 44, the hotkey right-aligned.
#[allow(clippy::too_many_arguments)]
fn draw_menu(
    pic: &mut Pic,
    list: &[Entry],
    right: i32,
    bottom: Option<i32>,
    top: Option<i32>,
    hover: Option<usize>,
    theme: &Theme,
    scale: f32,
) -> Vec<PxRect> {
    let p = theme.palette;
    let rows: Vec<i32> = list
        .iter()
        .map(|e| if matches!(e, Entry::Separator) { 9 } else { 32 })
        .collect();
    let height = px(8.0 + rows.iter().sum::<i32>() as f32, scale);
    // a sub menu without hotkeys is narrower, as the system sizes it
    let wide = list
        .iter()
        .any(|e| matches!(e, Entry::Item { accel, .. } if !accel.is_empty()));
    let width = px(if wide { 288.0 } else { 192.0 }, scale);
    let top = top.unwrap_or_else(|| bottom.unwrap_or(0) - height);
    let body = PxRect {
        left: right - width,
        top,
        right,
        bottom: top + height,
    };
    let m = px(24.0, scale);
    let mut c = Canvas::new((width + 2 * m) as usize, (height + 2 * m) as usize);
    let r = RectF::new(m as f32, m as f32, (m + width) as f32, (m + height) as f32);
    let rad = radius::LG * scale;
    for l in theme.shadows(&displaywise_platform::tokens::elevation::LEVEL_2) {
        c.shadow_rrect(r, rad, l.y * scale, l.blur * scale, l.color);
    }
    c.fill_rrect(r, rad, p.surface_flyout);
    c.stroke_rrect(r, rad, scale.round().max(1.0), p.stroke_card);
    let mut y = m + px(4.0, scale);
    let mut row_rects = Vec::new();
    for (i, e) in list.iter().enumerate() {
        let h = px(rows[i] as f32, scale);
        let row = PxRect {
            left: body.left,
            top: body.top + y - m,
            right: body.right,
            bottom: body.top + y - m + h,
        };
        row_rects.push(row);
        let (label, ic, accel, enabled, sub) = match e {
            Entry::Separator => {
                let ly = (y + h / 2) as f32;
                c.fill_rrect(
                    RectF::new(m as f32, ly, (m + width) as f32, ly + scale.max(1.0)),
                    0.0,
                    p.stroke_divider,
                );
                y += h;
                continue;
            }
            Entry::Item {
                label,
                icon,
                accel,
                enabled,
                ..
            } => (label.as_str(), *icon, accel.as_str(), *enabled, false),
            Entry::Sub { label, icon, .. } => (label.as_str(), *icon, "", true, true),
        };
        if hover == Some(i) {
            let hr = RectF::new(
                (m + px(4.0, scale)) as f32,
                (y + px(2.0, scale)) as f32,
                (m + width - px(4.0, scale)) as f32,
                (y + h - px(2.0, scale)) as f32,
            );
            c.fill_rrect(hr, radius::SM * scale, p.control_subtle_hover);
        }
        let fg = if enabled {
            p.text_primary
        } else {
            p.text_disabled
        };
        let isz = px(16.0, scale) as u32;
        if let Some(mask) = icon(ic, isz) {
            c.draw_mask(&mask, m + px(16.0, scale), y + (h - isz as i32) / 2, fg);
        }
        let size = px(typography::BODY.size, scale);
        let t = text(label, size, typography::BODY.weight);
        c.draw_mask(&t, m + px(44.0, scale), y + (h - t.height as i32) / 2, fg);
        let end = m + width - px(12.0, scale);
        if sub {
            let s = px(16.0, scale) as u32;
            if let Some(mask) = icon("chevron-right", s) {
                c.draw_mask(
                    &mask,
                    end - s as i32,
                    y + (h - s as i32) / 2,
                    p.text_secondary,
                );
            }
        } else if !accel.is_empty() {
            let csz = px(typography::CAPTION.size, scale);
            let t = text(accel, csz, typography::CAPTION.weight);
            let col = if enabled {
                p.text_secondary
            } else {
                p.text_disabled
            };
            c.draw_mask(&t, end - t.width as i32, y + (h - t.height as i32) / 2, col);
        }
        y += h;
    }
    blit(pic, &c, body.left - m, body.top - m);
    row_rects
}

fn menu_pictures(dir: &Path, sketches: Option<&Path>, report: &mut String) -> usize {
    let mut written = 0;
    let base = TrayState {
        panel_enabled: true,
        panel_hotkey: "Ctrl+Alt+P".into(),
        lock_enabled: true,
        locked: true,
        lock_hotkey: "Ctrl+Alt+L".into(),
        groups: vec![(1, "Code".into()), (2, "Writing".into())],
    };
    let empty = TrayState {
        locked: false,
        groups: Vec::new(),
        ..base.clone()
    };
    for (state_name, state) in [("groups", base), ("empty", empty)] {
        let list = entries(&state);
        let _ = writeln!(report, "tray menu, {state_name}:");
        for e in &list {
            match e {
                Entry::Item {
                    label,
                    icon,
                    accel,
                    enabled,
                    ..
                } => {
                    let _ = writeln!(
                        report,
                        "  [{icon}] {label}  {accel}{}",
                        if *enabled { "" } else { " (disabled)" }
                    );
                }
                Entry::Sub { label, icon, items } => {
                    let _ = writeln!(report, "  [{icon}] {label} >");
                    for i in items {
                        if let Entry::Item { label, icon, .. } = i {
                            let _ = writeln!(report, "      [{icon}] {label}");
                        } else {
                            let _ = writeln!(report, "      ----");
                        }
                    }
                }
                Entry::Separator => {
                    let _ = writeln!(report, "  ----");
                }
            }
        }
        for (pct, dpi) in [(100u32, 96u32), (115, 110)] {
            let scale = dpi as f32 / 96.0;
            for (name, theme) in [("light", Theme::LIGHT), ("dark", Theme::DARK)] {
                let draw = |p: &mut Pic, right: i32, bottom: i32| {
                    let hover = (state_name == "groups").then_some(2);
                    let rows = draw_menu(p, &list, right, Some(bottom), None, hover, &theme, scale);
                    if let Entry::Sub { items, .. } = &list[2] {
                        let row = rows[2];
                        draw_menu(
                            p,
                            items,
                            row.left - px(2.0, scale),
                            None,
                            Some(row.top - px(4.0, scale)),
                            None,
                            &theme,
                            scale,
                        );
                    }
                };
                let bg = if theme.dark {
                    [0x0d, 0x0e, 0x11]
                } else {
                    [0xe9, 0xeb, 0xef]
                };
                let mut pic = Pic::new(px(640.0, scale) as usize, px(360.0, scale) as usize, bg);
                draw(&mut pic, px(620.0, scale), px(340.0, scale));
                pic.write(&dir.join(format!("v02-p14-tray-menu-{state_name}-{name}-{pct}.png")));
                written += 1;
                if let Some(sk) = sketches {
                    if let Some(s) =
                        Pic::read(&sk.join(format!("15-a-{state_name}-{name}-{pct}.png")))
                    {
                        let (desk, work) = sketch_desk(scale, 460.0);
                        let build = on_sketch_frame(&s, desk, work, |p| {
                            draw(
                                p,
                                desk.right - px(80.0, scale),
                                work.bottom - px(8.0, scale),
                            );
                        });
                        s.beside(&build).write(&dir.join(format!(
                            "v02-p14-compare-tray-menu-{state_name}-{name}-{pct}.png"
                        )));
                        written += 1;
                    }
                }
            }
        }
    }
    written
}

#[test]
#[ignore = "writes PNG files; set DW_SCREENS_PNG_DIR"]
fn native_screen_pictures() {
    let Some(dir) = std::env::var_os("DW_SCREENS_PNG_DIR").map(PathBuf::from) else {
        eprintln!("DW_SCREENS_PNG_DIR is not set; nothing written");
        return;
    };
    let sketches = std::env::var_os("DW_SCREENS_SKETCH_DIR").map(PathBuf::from);
    std::fs::create_dir_all(&dir).expect("output folder");
    let mut report = String::new();
    let mut written = toast_pictures(&dir, sketches.as_deref(), &mut report);
    written += identify_pictures(&dir);
    written += menu_pictures(&dir, sketches.as_deref(), &mut report);
    std::fs::write(dir.join("v02-p14-sizes-and-menu.txt"), &report).expect("report");
    eprintln!("{written} pictures written");
}
