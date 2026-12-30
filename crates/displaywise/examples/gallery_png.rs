//! Gallery pictures without a window: renders every shared component in the
//! software renderer and writes light and dark PNG files at 100 and 115
//! percent into the folder given as the only argument.
//! `cargo run -p displaywise --example gallery_png -- <folder>`

#[allow(dead_code)]
#[path = "../src/ui/mod.rs"]
mod ui;

use displaywise_platform::capture::encode_png_bgra;
use displaywise_platform::theme::Theme;
use eframe::egui;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::args_os()
        .nth(1)
        .map(std::path::PathBuf::from)
        .ok_or("give the output folder")?;
    std::fs::create_dir_all(&dir)?;
    let (fonts, loaded) = ui::fonts::definitions(&ui::fonts::SystemFonts::new());
    println!("fonts: {loaded:?}");
    for (name, theme) in [("light", Theme::LIGHT), ("dark", Theme::DARK)] {
        for (pct, scale) in [(100, 1.0f32), (115, 1.15)] {
            let ctx = egui::Context::default();
            ctx.set_fonts(fonts.clone());
            ui::style::apply(&ctx, &theme);
            let mut state = ui::gallery::GalleryState::default();
            let bg = ui::c32(theme.palette.surface_layer);
            let pic = ui::headless::Renderer::default().render(
                &ctx,
                egui::vec2(1000.0, 1500.0),
                scale,
                bg,
                3,
                |ui| {
                    egui::Frame::new()
                        .inner_margin(24)
                        .show(ui, |ui| ui::gallery::show(ui, &mut state));
                },
            );
            let png = encode_png_bgra(pic.width as u32, pic.height as u32, &pic.bgra())?;
            let file = dir.join(format!("gallery-{name}-{pct}.png"));
            std::fs::write(&file, png)?;
            println!("wrote {}", file.display());
        }
    }
    Ok(())
}
