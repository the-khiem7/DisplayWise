//! Headless pictures of the quick panel (Windows only, `#[ignore]`): every
//! state in light and dark at 100 and 115 percent, drawn by the real
//! renderer with the system font and the icon set onto a canvas, never in a
//! window. The states come from the real model over the fake platform, so
//! no action runs and no setting is read.
//!
//! `DW_PANEL_PNG_DIR=<folder> cargo test -p displaywise --bins panel::snapshot -- --ignored`
//!
//! With `DW_PANEL_SKETCH_DIR` set to the folder of the sketch renders, a
//! side-by-side picture (sketch left, build right) is written per sketch
//! state. A text file lists the measured sizes in points and the
//! accessibility tree of each state.

use super::fake::FakePlatform;
use super::model::{CursorView, MicState, Model};
use crate::groups::launch::EntryResult;
use crate::groups::runner::RunState;
use displaywise_platform::overlay::text_line;
use displaywise_platform::panel_a11y;
use displaywise_platform::panel_draw::{render, Look};
use displaywise_platform::panel_layout::{layout, surface_margin, Layout, PanelItem};
use displaywise_platform::raster::{Canvas, Mask};
use displaywise_platform::theme::Theme;
use displaywise_platform::{icons, ProjectionMode};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

struct Shot {
    name: &'static str,
    model: Model,
    groups: Vec<(u64, String)>,
    running: bool,
    look: Look,
}

fn groups() -> Vec<(u64, String)> {
    vec![(1, "Code".to_owned()), (2, "Writing".to_owned())]
}

fn shots() -> Vec<Shot> {
    let p = FakePlatform::new();
    let base = || {
        let mut m = Model::new();
        m.mic = MicState::Live;
        m.cursor = CursorView::Off;
        m.mode = Some(ProjectionMode::Extend);
        m
    };
    let plain = |name, model| Shot {
        name,
        model,
        groups: groups(),
        running: false,
        look: Look::default(),
    };
    let mut out = vec![plain("rest", base())];

    let mut active = base();
    active.mic = MicState::Muted;
    active.set_cursor(CursorView::On("\\\\.\\DISPLAY1".to_owned()));
    out.push(Shot {
        look: Look {
            focus: Some(PanelItem::CursorLock),
            ..Look::default()
        },
        ..plain("active", active)
    });

    let mut launching = base();
    launching.group_progress(&RunState {
        group_id: 1,
        group_name: "Code".to_owned(),
        entry_names: vec!["a.exe".into(), "b.exe".into(), "c.exe".into()],
        results: vec![Some(EntryResult::Placed), None, None],
        done: false,
    });
    out.push(Shot {
        running: true,
        look: Look {
            spin: 0.6,
            ..Look::default()
        },
        ..plain("launching", launching)
    });

    let mut empty = base();
    p.set_mic(None);
    empty.refresh_mic(&p);
    empty.press(PanelItem::Mic, &p);
    out.push(Shot {
        groups: Vec::new(),
        ..plain("empty", empty)
    });

    out.push(Shot {
        look: Look {
            hover: vec![
                (PanelItem::ShowDesktop, 1.0),
                (PanelItem::Projection(ProjectionMode::Duplicate), 1.0),
            ],
            ..Look::default()
        },
        ..plain("hover", base())
    });
    out.push(Shot {
        look: Look {
            hover: vec![(PanelItem::Group(2), 1.0)],
            press: vec![(PanelItem::Group(2), 1.0), (PanelItem::Mic, 1.0)],
            ..Look::default()
        },
        ..plain("pressed", base())
    });

    let mut disabled = base();
    disabled.cursor = CursorView::Disabled;
    disabled.mode = None;
    out.push(Shot {
        running: true,
        look: Look {
            focus: Some(PanelItem::Projection(ProjectionMode::PcScreenOnly)),
            ..Look::default()
        },
        ..plain("disabled", disabled)
    });
    assert!(p.calls().is_empty(), "no action ran");
    out
}

fn text(t: &str, px: i32, weight: u16) -> Mask {
    text_line(t, px, weight)
}

fn icon(name: &str, px: u32) -> Option<Mask> {
    icons::rasterize(name, px)
}

/// The canvas over a solid background as RGB rows.
fn over(canvas: &Canvas, bg: [u8; 3]) -> Vec<u8> {
    let mut rgb = Vec::with_capacity(canvas.width * canvas.height * 3);
    for p in &canvas.pixels {
        let a = (p >> 24) & 255;
        let mix = |shift: u32, b: u8| -> u8 {
            (((p >> shift) & 255) + (b as u32 * (255 - a) + 127) / 255).min(255) as u8
        };
        rgb.extend_from_slice(&[mix(16, bg[0]), mix(8, bg[1]), mix(0, bg[2])]);
    }
    rgb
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

/// A sketch render as RGB with its size.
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

/// Sketch left, build right: the build body is placed where the sketch has
/// its panel (12 points from the right edge, 90 points above the bottom of
/// the frame, which holds the taskbar and the caption line).
fn side_by_side(
    sketch: &(usize, usize, Vec<u8>),
    canvas: &Canvas,
    l: &Layout,
    scale: f32,
) -> (usize, usize, Vec<u8>) {
    let (sw, sh, srgb) = sketch;
    let gap = 16;
    let (w, h) = (sw * 2 + gap, *sh);
    let bg = [
        srgb[3 * (10 * sw + 10)],
        srgb[3 * (10 * sw + 10) + 1],
        srgb[3 * (10 * sw + 10) + 2],
    ];
    let mut out = vec![255u8; w * h * 3];
    for y in 0..h {
        for x in 0..*sw {
            let s = 3 * (y * sw + x);
            let d = 3 * (y * w + x);
            out[d..d + 3].copy_from_slice(&srgb[s..s + 3]);
            let d2 = 3 * (y * w + sw + gap + x);
            out[d2..d2 + 3].copy_from_slice(&bg);
        }
    }
    let m = surface_margin(l.dpi) as i64;
    let body_right = *sw as i64 - (12.0 * scale).round() as i64;
    let body_bottom = *sh as i64 - (90.0 * scale).round() as i64;
    let ox = body_right - l.width as i64 - m;
    let oy = body_bottom - l.height as i64 - m;
    let rgb = over(canvas, bg);
    for cy in 0..canvas.height {
        for cx in 0..canvas.width {
            let (x, y) = (ox + cx as i64, oy + cy as i64);
            if x < 0 || y < 0 || x >= *sw as i64 || y >= h as i64 {
                continue;
            }
            let s = 3 * (cy * canvas.width + cx);
            let d = 3 * (y as usize * w + sw + gap + x as usize);
            out[d..d + 3].copy_from_slice(&rgb[s..s + 3]);
        }
    }
    (w, h, out)
}

fn sizes(l: &Layout, scale: f32, out: &mut String) {
    let pt = |v: i32| v as f32 / scale;
    let r = |r: displaywise_platform::geometry::PxRect| {
        format!(
            "{:.1} x {:.1} at {:.1}, {:.1}",
            pt(r.width()),
            pt(r.height()),
            pt(r.left),
            pt(r.top)
        )
    };
    let _ = writeln!(out, "  body {:.1} x {:.1}", pt(l.width), pt(l.height));
    let _ = writeln!(out, "  header {}", r(l.header));
    let _ = writeln!(out, "  mark {}", r(l.mark));
    for c in &l.cells {
        let _ = writeln!(out, "  {:?} {}", c.kind, r(c.rect));
    }
    let _ = writeln!(out, "  segmented {}", r(l.segmented));
    if let Some(e) = l.empty {
        let _ = writeln!(out, "  empty card {}", r(e));
    }
    if let Some(s) = l.status {
        let _ = writeln!(out, "  status {}", r(s));
    }
}

#[test]
#[ignore = "writes PNG files; set DW_PANEL_PNG_DIR"]
fn quick_panel_pictures() {
    let Some(dir) = std::env::var_os("DW_PANEL_PNG_DIR").map(PathBuf::from) else {
        eprintln!("DW_PANEL_PNG_DIR is not set; nothing written");
        return;
    };
    let sketches = std::env::var_os("DW_PANEL_SKETCH_DIR").map(PathBuf::from);
    std::fs::create_dir_all(&dir).expect("output folder");
    let mut report = format!(
        "faces (regular, semibold, bold): {:?}\n",
        displaywise_platform::overlay::text_faces()
    );
    let mut written = 0;
    for shot in shots() {
        let view = shot.model.view(&shot.groups, shot.running);
        for (pct, dpi) in [(100u32, 96u32), (115, 110)] {
            let scale = dpi as f32 / 96.0;
            let l = layout(&view, dpi);
            if pct == 100 || shot.name == "rest" {
                let _ = writeln!(report, "{} at {pct} percent (points):", shot.name);
                sizes(&l, scale, &mut report);
            }
            for (theme_name, theme, bg) in [
                ("light", Theme::LIGHT, [0xe9, 0xeb, 0xef]),
                ("dark", Theme::DARK, [0x0d, 0x0e, 0x11]),
            ] {
                let canvas = render(&l, &view, &shot.look, &theme, &text, &icon);
                let rgb = over(&canvas, bg);
                let name = format!("v02-p12-{}-{theme_name}-{pct}.png", shot.name);
                write_rgb(&dir.join(&name), canvas.width, canvas.height, &rgb);
                written += 1;
                if let Some(sk) = &sketches {
                    let file = sk.join(format!("01-a-{}-{theme_name}-{pct}.png", shot.name));
                    if let Some(sketch) = read_rgb(&file) {
                        let (w, h, out) = side_by_side(&sketch, &canvas, &l, scale);
                        let name = format!("v02-p12-compare-{}-{theme_name}-{pct}.png", shot.name);
                        write_rgb(&dir.join(name), w, h, &out);
                        written += 1;
                    }
                }
            }
        }
        let l = layout(&view, 96);
        let m = surface_margin(96);
        let focus = shot.look.focus;
        let tree = panel_a11y::tree(&l, &view, focus, (m, m));
        let _ = writeln!(
            report,
            "{} accessibility tree:\n{}",
            shot.name,
            panel_a11y::dump(&tree)
        );
        // every pressable cell has a node with a name
        for c in &l.cells {
            assert!(panel_a11y::item_for(&l, panel_a11y::node_id(c.kind)).is_some());
        }
    }
    std::fs::write(dir.join("v02-p12-sizes-and-tree.txt"), &report).expect("report");
    eprintln!("{written} pictures written");
}
