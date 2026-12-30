//! The brand mark (a teal rounded square with two side-by-side panes, the
//! right one dimmed), drawn in code: the tray icon, the navigation header,
//! the first run window and the About page use the same pixels.

use eframe::egui::{self, Color32, ColorImage, Rect, TextureHandle, TextureOptions};

/// True when (u, v) lies inside the rounded rectangle at (x, y) of size w by h with corner radius r.
fn in_round_rect(u: f32, v: f32, x: f32, y: f32, w: f32, h: f32, r: f32) -> bool {
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    let dx = (u - cx).abs() - (w / 2.0 - r);
    let dy = (v - cy).abs() - (h / 2.0 - r);
    dx.max(0.0).hypot(dy.max(0.0)) <= r && dx <= r && dy <= r
}

/// Colour of the mark at a point of its 64 by 64 drawing; `None` is outside the square.
fn mark_sample(u: f32, v: f32) -> Option<[u8; 4]> {
    const TEAL: [u8; 3] = [0x0a, 0x7f, 0x70];
    if !in_round_rect(u, v, 0.0, 0.0, 64.0, 64.0, 16.0) {
        return None;
    }
    if in_round_rect(u, v, 13.0, 13.0, 17.0, 38.0, 6.0) {
        return Some([0xff, 0xff, 0xff, 255]);
    }
    if in_round_rect(u, v, 34.0, 13.0, 17.0, 38.0, 6.0) {
        // White at 55 percent over the teal.
        let mix = |c: u8| (c as f32 * 0.45 + 255.0 * 0.55) as u8;
        return Some([mix(TEAL[0]), mix(TEAL[1]), mix(TEAL[2]), 255]);
    }
    Some([TEAL[0], TEAL[1], TEAL[2], 255])
}

/// The mark as RGBA pixels, drawn with 4 by 4 samples per pixel so the edges are smooth.
pub fn mark_rgba(size: u32) -> Vec<u8> {
    const N: u32 = 4;
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let (mut r, mut g, mut b, mut hits) = (0u32, 0u32, 0u32, 0u32);
            for sy in 0..N {
                for sx in 0..N {
                    let u = (x as f32 + (sx as f32 + 0.5) / N as f32) * 64.0 / size as f32;
                    let v = (y as f32 + (sy as f32 + 0.5) / N as f32) * 64.0 / size as f32;
                    if let Some(c) = mark_sample(u, v) {
                        r += c[0] as u32;
                        g += c[1] as u32;
                        b += c[2] as u32;
                        hits += 1;
                    }
                }
            }
            if hits == 0 {
                rgba.extend_from_slice(&[0, 0, 0, 0]);
            } else {
                let alpha = (hits * 255 / (N * N)) as u8;
                rgba.extend_from_slice(&[
                    (r / hits) as u8,
                    (g / hits) as u8,
                    (b / hits) as u8,
                    alpha,
                ]);
            }
        }
    }
    rgba
}

fn texture(ctx: &egui::Context, px: u32) -> TextureHandle {
    let id = egui::Id::unique(("dw-mark", px));
    if let Some(t) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        return t;
    }
    let image = ColorImage::from_rgba_unmultiplied([px as usize, px as usize], &mark_rgba(px));
    let t = ctx.load_texture(format!("dw-mark-{px}"), image, TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    t
}

/// The size of the window icon image; eframe scales it to the small (title
/// bar) and large (taskbar, Alt+Tab) icon sizes of the display.
pub const WINDOW_ICON: u32 = 256;

/// The settings and welcome window icon: the mark, for the title bar and the
/// taskbar. Without it the window shows the framework's own icon.
pub fn window_icon() -> egui::IconData {
    egui::IconData {
        rgba: mark_rgba(WINDOW_ICON),
        width: WINDOW_ICON,
        height: WINDOW_ICON,
    }
}

/// Paints the mark into `rect` (square), sharp at the current scale.
pub fn paint(ui: &egui::Ui, rect: Rect) {
    let px = (rect.width() * ui.ctx().pixels_per_point())
        .round()
        .max(1.0) as u32;
    let t = texture(ui.ctx(), px);
    ui.painter().image(
        t.id(),
        rect,
        Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        Color32::WHITE,
    );
}

#[cfg(test)]
mod tests {
    use super::{mark_rgba, window_icon, WINDOW_ICON};

    /// The window icon and the icon in the executable have pixels at the
    /// small, large, extra large and jumbo sizes.
    #[test]
    fn the_icons_have_pixels_at_16_32_48_and_256() {
        for size in [16u32, 32, 48, 256] {
            let px = mark_rgba(size);
            assert_eq!(px.len(), (size * size * 4) as usize);
            let opaque = px.chunks(4).filter(|p| p[3] == 255).count();
            assert!(
                opaque > (size * size / 2) as usize,
                "the mark fills the icon at {size}"
            );
        }
        let w = window_icon();
        assert_eq!((w.width, w.height), (WINDOW_ICON, WINDOW_ICON));
        assert!(w.rgba.chunks(4).any(|p| p[3] == 255));
        // the .ico the build embeds as the executable resource
        let ico = include_bytes!("../../../../assets/displaywise.ico");
        assert_eq!(&ico[..4], &[0, 0, 1, 0], "an icon file");
        let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
        let mut sizes = Vec::new();
        for i in 0..count {
            let e = &ico[6 + 16 * i..6 + 16 * (i + 1)];
            let side = if e[0] == 0 { 256 } else { e[0] as u32 };
            let len = u32::from_le_bytes([e[8], e[9], e[10], e[11]]) as usize;
            let at = u32::from_le_bytes([e[12], e[13], e[14], e[15]]) as usize;
            assert!(len > 0 && at + len <= ico.len(), "entry {side} has data");
            sizes.push(side);
        }
        for size in [16, 32, 48, 256] {
            assert!(sizes.contains(&size), "the executable icon has {size}");
        }
    }

    fn pixel(px: &[u8], size: usize, x: usize, y: usize) -> [u8; 4] {
        let o = (y * size + x) * 4;
        [px[o], px[o + 1], px[o + 2], px[o + 3]]
    }

    /// At both tray sizes the corners are transparent, the left pane is white, the right pane is a
    /// lighter teal and the gap between the panes is teal at 32 px and a blend of both panes at 16 px.
    #[test]
    fn mark_shows_two_panes_on_teal_at_16_and_32_px() {
        for size in [16usize, 32] {
            let px = mark_rgba(size as u32);
            let at = |u: f32, v: f32| {
                pixel(
                    &px,
                    size,
                    (u / 64.0 * size as f32) as usize,
                    (v / 64.0 * size as f32) as usize,
                )
            };
            assert_eq!(
                at(0.5, 0.5)[3],
                0,
                "corner is outside the rounded square (size {size})"
            );
            assert_eq!(
                at(21.0, 32.0),
                [0xff, 0xff, 0xff, 0xff],
                "left pane is white (size {size})"
            );
            let right = at(42.0, 32.0);
            assert!(
                right[0] > 0x60 && right[0] < 0xf0 && right[3] == 0xff,
                "right pane is dimmed (size {size})"
            );
            let gap = at(32.0, 32.0);
            assert!(
                gap != [0xff, 0xff, 0xff, 0xff],
                "the gap is not white (size {size})"
            );
            if size == 32 {
                assert_eq!(
                    gap,
                    [0x0a, 0x7f, 0x70, 0xff],
                    "gap between the panes is teal"
                );
            }
        }
    }
}
