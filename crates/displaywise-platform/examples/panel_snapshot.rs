//! Renders the switcher panel and the number badge into PNG files, for both
//! looks, one and two displays and several display scales. No window is shown
//! and no system setting is read or written: the look is a parameter.
//!
//! Usage: `cargo run -p displaywise-platform --example panel_snapshot -- <out dir>`
//! (default: a folder in the temp directory). Windows only.

#[cfg(windows)]
fn main() {
    use displaywise_platform::geometry::PxRect;
    use displaywise_platform::overlay::text_mask;
    use displaywise_platform::panel_render::{
        badge_surface, panel_surface, render_badge, render_panel, PanelView, Theme,
    };
    use displaywise_platform::raster::Canvas;
    use displaywise_platform::switcher_panel::{
        badge_rect, panel_geometry, DisplayArea, Hit, Region,
    };

    fn write_png(path: &std::path::Path, canvas: &Canvas, background: [u8; 3]) {
        let mut rgb = Vec::with_capacity(canvas.width * canvas.height * 3);
        for p in &canvas.pixels {
            // The canvas is premultiplied, so "over" is src + bg * (1 - a).
            let a = (p >> 24) & 255;
            let mix = |shift: u32, bg: u8| -> u8 {
                (((p >> shift) & 255) + (bg as u32 * (255 - a) + 127) / 255).min(255) as u8
            };
            rgb.extend_from_slice(&[
                mix(16, background[0]),
                mix(8, background[1]),
                mix(0, background[2]),
            ]);
        }
        let file = std::fs::File::create(path).expect("create png");
        let mut enc = png::Encoder::new(
            std::io::BufWriter::new(file),
            canvas.width as u32,
            canvas.height as u32,
        );
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()
            .and_then(|mut w| w.write_image_data(&rgb))
            .expect("write png");
    }

    let out = std::env::args()
        .nth(1)
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("dw-panel-snapshot"));
    std::fs::create_dir_all(&out).expect("output folder");

    let areas = |n: usize, dpi: u32| -> Vec<DisplayArea> {
        (0..n)
            .map(|i| {
                let monitor = PxRect::from_size(2560 * i as i32, 0, 2560, 1440);
                DisplayArea {
                    number: i as u32 + 1,
                    monitor,
                    work: monitor,
                    dpi,
                }
            })
            .collect()
    };
    let looks: [(&str, Theme, [u8; 3]); 2] = [
        ("light", Theme::LIGHT, [0xe9, 0xeb, 0xef]),
        ("dark", Theme::DARK, [0x0d, 0x0e, 0x11]),
    ];
    println!(
        "scale dpi displays card_display(WxH) card_layout(WxH) button box (px divided by scale)"
    );
    for percent in [100u32, 125, 150, 175, 200] {
        let dpi = 96 * percent / 100;
        let s = percent as f32 / 100.0;
        for n in [1usize, 2] {
            let a = areas(n, dpi);
            let g = panel_geometry(&a, (1280, 300), PxRect::from_size(600, 400, 700, 500))
                .expect("geometry");
            let b = g.buttons[0].1;
            let bx = g.boxes[0];
            println!(
                "{percent} {dpi} {n} {:.1}x{:.1} {:.1}x{:.1} {:.1}x{:.1} {:.1}x{:.1}  raw {}x{} {}x{} {}x{} {}x{} gap {}",
                g.display_card.width() as f32 / s, g.display_card.height() as f32 / s,
                g.layout_card.width() as f32 / s, g.layout_card.height() as f32 / s,
                b.width() as f32 / s, b.height() as f32 / s,
                bx.width() as f32 / s, bx.height() as f32 / s,
                g.display_card.width(), g.display_card.height(),
                g.layout_card.width(), g.layout_card.height(),
                b.width(), b.height(), bx.width(), bx.height(),
                g.layout_card.top - g.display_card.bottom,
            );
            let cell = g.region_cell(Region::Left);
            let hovers: [(&str, Option<Hit>); 3] = [
                ("idle", None),
                ("hover-left", Some(Hit::Region(Region::Left))),
                ("hover-button", Some(Hit::Display(n - 1))),
            ];
            let _ = cell;
            for (name, theme, bg) in &looks {
                for (state, hot) in &hovers {
                    let view = PanelView {
                        numbers: (1..=n as u32).collect(),
                        target: 0,
                        hot: *hot,
                    };
                    let canvas = render_panel(&g, &view, theme, &text_mask);
                    let _ = panel_surface(&g);
                    write_png(
                        &out.join(format!("panel-{name}-{n}d-{percent}-{state}.png")),
                        &canvas,
                        *bg,
                    );
                }
            }
        }
        let a = areas(1, dpi);
        let badge = badge_rect(&a[0]);
        let _ = badge_surface(badge, dpi);
        for (name, theme, bg) in &looks {
            for lit in [false, true] {
                let canvas = render_badge(2, lit, dpi, theme, &text_mask);
                let tag = if lit { "lit" } else { "plain" };
                write_png(
                    &out.join(format!("badge-{name}-{percent}-{tag}.png")),
                    &canvas,
                    *bg,
                );
            }
        }
    }
    println!("written to {}", out.display());
}

#[cfg(not(windows))]
fn main() {
    eprintln!("panel_snapshot runs on Windows only");
}
