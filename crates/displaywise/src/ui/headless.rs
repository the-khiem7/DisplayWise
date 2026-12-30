//! Renders egui output to pixels in software, with no window and no GPU:
//! the tessellated triangles are filled with their vertex colours and
//! textures and blended in premultiplied alpha, as the GPU renderers do.
//! Used by tests and the gallery picture tool.

use eframe::egui::{self, epaint, Color32, ImageData, RawInput, TextureId};
use std::collections::HashMap;

/// An RGBA picture in premultiplied alpha, top row first.
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<[f32; 4]>,
}

impl Picture {
    /// The pixel as 8-bit RGBA.
    pub fn get(&self, x: usize, y: usize) -> [u8; 4] {
        let p = self.pixels[y * self.width + x];
        p.map(|v| (v * 255.0).round().clamp(0.0, 255.0) as u8)
    }

    /// The picture as blue, green, red, unused bytes for the PNG encoder.
    pub fn bgra(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.pixels.len() * 4);
        for y in 0..self.height {
            for x in 0..self.width {
                let [r, g, b, a] = self.get(x, y);
                out.extend_from_slice(&[b, g, r, a]);
            }
        }
        out
    }
}

struct Texture {
    width: usize,
    height: usize,
    pixels: Vec<Color32>,
}

/// Keeps the textures egui sends between frames.
#[derive(Default)]
pub struct Renderer {
    textures: HashMap<TextureId, Texture>,
}

impl Renderer {
    fn apply(&mut self, delta: &egui::TexturesDelta) {
        for (id, list) in &delta.set {
            for d in list {
                self.apply_one(*id, d);
            }
        }
    }

    fn apply_one(&mut self, id: TextureId, d: &epaint::ImageDelta) {
        {
            let ImageData::Color(img) = &d.image;
            let [w, h] = img.resolution();
            match d.pos {
                None => {
                    self.textures.insert(
                        id,
                        Texture {
                            width: w,
                            height: h,
                            pixels: img.pixels().to_vec(),
                        },
                    );
                }
                Some([px, py]) => {
                    if let Some(t) = self.textures.get_mut(&id) {
                        for y in 0..h {
                            for x in 0..w {
                                if px + x < t.width && py + y < t.height {
                                    t.pixels[(py + y) * t.width + px + x] = img.pixels()[y * w + x];
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    fn sample(&self, id: TextureId, u: f32, v: f32) -> [f32; 4] {
        let Some(t) = self.textures.get(&id) else {
            return [1.0; 4];
        };
        let x = (u * t.width as f32 - 0.5).clamp(0.0, t.width as f32 - 1.0);
        let y = (v * t.height as f32 - 0.5).clamp(0.0, t.height as f32 - 1.0);
        let (x0, y0) = (x.floor() as usize, y.floor() as usize);
        let (x1, y1) = ((x0 + 1).min(t.width - 1), (y0 + 1).min(t.height - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let px = |x: usize, y: usize| {
            let c = t.pixels[y * t.width + x];
            [c.r(), c.g(), c.b(), c.a()].map(|v| v as f32 / 255.0)
        };
        let (a, b, c, d) = (px(x0, y0), px(x1, y0), px(x0, y1), px(x1, y1));
        let mut out = [0.0; 4];
        for i in 0..4 {
            let top = a[i] + (b[i] - a[i]) * fx;
            let bottom = c[i] + (d[i] - c[i]) * fx;
            out[i] = top + (bottom - top) * fy;
        }
        out
    }

    /// Runs `frames` passes of `ui_fn` and paints the last one on `background`.
    pub fn render(
        &mut self,
        ctx: &egui::Context,
        size_points: egui::Vec2,
        pixels_per_point: f32,
        background: Color32,
        frames: usize,
        mut ui_fn: impl FnMut(&mut egui::Ui),
    ) -> Picture {
        let mut output = None;
        for i in 0..frames.max(1) {
            let mut input = RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size_points)),
                time: Some(i as f64 / 60.0),
                ..Default::default()
            };
            input
                .viewports
                .entry(egui::ViewportId::ROOT)
                .or_default()
                .native_pixels_per_point = Some(pixels_per_point);
            let mut out = ctx.run_ui(input, &mut ui_fn);
            self.apply(&out.textures_delta);
            out.textures_delta.clear();
            output = Some(out);
        }
        let out = output.expect("at least one frame");
        let ppp = out.pixels_per_point;
        let width = (size_points.x * ppp).round() as usize;
        let height = (size_points.y * ppp).round() as usize;
        let bg = [
            background.r(),
            background.g(),
            background.b(),
            background.a(),
        ]
        .map(|v| v as f32 / 255.0);
        let mut pic = Picture {
            width,
            height,
            pixels: vec![bg; width * height],
        };
        for prim in ctx.tessellate(out.shapes, ppp) {
            let epaint::Primitive::Mesh(mesh) = &prim.primitive else {
                continue;
            };
            let clip = prim.clip_rect;
            let cx0 = (clip.min.x * ppp).max(0.0) as usize;
            let cy0 = (clip.min.y * ppp).max(0.0) as usize;
            let cx1 = ((clip.max.x * ppp).ceil() as usize).min(width);
            let cy1 = ((clip.max.y * ppp).ceil() as usize).min(height);
            for tri in mesh.indices.as_chunks::<3>().0 {
                let v = [0, 1, 2].map(|k| &mesh.vertices[tri[k] as usize]);
                let p = v.map(|v| (v.pos.x * ppp, v.pos.y * ppp));
                let area =
                    (p[1].0 - p[0].0) * (p[2].1 - p[0].1) - (p[2].0 - p[0].0) * (p[1].1 - p[0].1);
                if area.abs() < 1e-6 {
                    continue;
                }
                let minx = (p
                    .iter()
                    .map(|q| q.0)
                    .fold(f32::MAX, f32::min)
                    .floor()
                    .max(0.0) as usize)
                    .max(cx0);
                let maxx =
                    (p.iter().map(|q| q.0).fold(f32::MIN, f32::max).ceil() as usize).min(cx1);
                let miny = (p
                    .iter()
                    .map(|q| q.1)
                    .fold(f32::MAX, f32::min)
                    .floor()
                    .max(0.0) as usize)
                    .max(cy0);
                let maxy =
                    (p.iter().map(|q| q.1).fold(f32::MIN, f32::max).ceil() as usize).min(cy1);
                let cols = v.map(|v| {
                    [v.color.r(), v.color.g(), v.color.b(), v.color.a()].map(|c| c as f32 / 255.0)
                });
                for y in miny..maxy {
                    for x in minx..maxx {
                        let (sx, sy) = (x as f32 + 0.5, y as f32 + 0.5);
                        let w0 =
                            ((p[1].0 - sx) * (p[2].1 - sy) - (p[2].0 - sx) * (p[1].1 - sy)) / area;
                        let w1 =
                            ((p[2].0 - sx) * (p[0].1 - sy) - (p[0].0 - sx) * (p[2].1 - sy)) / area;
                        let w2 = 1.0 - w0 - w1;
                        if w0 < -1e-4 || w1 < -1e-4 || w2 < -1e-4 {
                            continue;
                        }
                        let u = w0 * v[0].uv.x + w1 * v[1].uv.x + w2 * v[2].uv.x;
                        let t = w0 * v[0].uv.y + w1 * v[1].uv.y + w2 * v[2].uv.y;
                        let tex = self.sample(mesh.texture_id, u, t);
                        let dst = &mut pic.pixels[y * width + x];
                        let mut src = [0.0f32; 4];
                        for i in 0..4 {
                            src[i] = (w0 * cols[0][i] + w1 * cols[1][i] + w2 * cols[2][i]) * tex[i];
                        }
                        for i in 0..4 {
                            dst[i] = src[i] + dst[i] * (1.0 - src[3]);
                        }
                    }
                }
            }
        }
        pic
    }
}
