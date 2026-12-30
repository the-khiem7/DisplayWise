//! The icon set as egui textures: each icon is rasterised once per pixel size
//! as a white coverage image and tinted when it is drawn, so one texture
//! serves every colour and state.

use displaywise_platform::icons;
use eframe::egui::{self, Color32, ColorImage, Pos2, Rect, TextureHandle, TextureOptions};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

type Cache = Arc<Mutex<HashMap<(&'static str, u32), Option<TextureHandle>>>>;

fn cache(ctx: &egui::Context) -> Cache {
    ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<Cache>(egui::Id::unique("dw-icons"))
            .clone()
    })
}

/// The pixel size an icon of `points` gets at the context scale.
pub fn pixel_size(points: f32, pixels_per_point: f32) -> u32 {
    (points * pixels_per_point).round().max(1.0) as u32
}

/// The white coverage image of an icon.
pub fn image(name: &str, px: u32) -> Option<ColorImage> {
    let mask = icons::rasterize(name, px)?;
    let pixels = mask
        .data
        .iter()
        .map(|&a| Color32::from_rgba_premultiplied(a, a, a, a))
        .collect();
    Some(ColorImage::new([mask.width, mask.height], pixels))
}

/// The texture of an icon at a pixel size, made on first use.
pub fn texture(ctx: &egui::Context, name: &'static str, px: u32) -> Option<TextureHandle> {
    let cache = cache(ctx);
    let mut map = cache.lock().ok()?;
    map.entry((name, px))
        .or_insert_with(|| {
            image(name, px).map(|img| {
                ctx.load_texture(format!("icon-{name}-{px}"), img, TextureOptions::LINEAR)
            })
        })
        .clone()
}

/// Paints an icon of `points` size centred in `rect` with a colour. Unknown
/// icons paint nothing.
pub fn paint(ui: &egui::Ui, name: &'static str, points: f32, center: Pos2, color: Color32) {
    let ppp = ui.ctx().pixels_per_point();
    let px = pixel_size(points, ppp);
    let Some(tex) = texture(ui.ctx(), name, px) else {
        return;
    };
    // Snap to whole pixels so the strokes stay crisp.
    let side = px as f32 / ppp;
    let min = Pos2::new(
        ((center.x - side / 2.0) * ppp).round() / ppp,
        ((center.y - side / 2.0) * ppp).round() / ppp,
    );
    let rect = Rect::from_min_size(min, egui::vec2(side, side));
    let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    ui.painter().image(tex.id(), rect, uv, color);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_follow_the_scale() {
        assert_eq!(pixel_size(20.0, 1.0), 20);
        assert_eq!(pixel_size(20.0, 1.15), 23);
        assert_eq!(pixel_size(16.0, 1.25), 20);
        assert_eq!(pixel_size(0.1, 1.0), 1);
    }

    #[test]
    fn the_image_is_white_coverage() {
        let img = image("mic", 20).unwrap();
        assert_eq!(img.resolution(), [20, 20]);
        assert!(img.pixels().iter().any(|p| p.a() == 255));
        assert!(img.pixels().iter().all(|p| p.r() == p.a()));
        assert!(image("nope", 20).is_none());
    }

    #[test]
    fn textures_are_made_once_per_size() {
        let ctx = egui::Context::default();
        let a = texture(&ctx, "add", 20).unwrap();
        let b = texture(&ctx, "add", 20).unwrap();
        assert_eq!(a.id(), b.id());
        assert_ne!(texture(&ctx, "add", 24).unwrap().id(), a.id());
    }
}
