//! A tiny software canvas for the switcher panel: anti-aliased rounded
//! rectangles, soft shadows and coverage masks (for text), composited onto a
//! premultiplied 32-bit canvas that a layered window can show with per-pixel
//! alpha. No OS calls.

/// A colour with straight (not premultiplied) alpha.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// The same colour with its alpha multiplied by `factor` (0 to 1).
    pub fn faded(self, factor: f32) -> Self {
        Self {
            a: (self.a as f32 * factor.clamp(0.0, 1.0)).round() as u8,
            ..self
        }
    }
}

/// A rectangle with fractional edges, in canvas pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RectF {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl RectF {
    pub fn new(left: f32, top: f32, right: f32, bottom: f32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    pub fn width(&self) -> f32 {
        self.right - self.left
    }

    pub fn height(&self) -> f32 {
        self.bottom - self.top
    }

    /// The rectangle grown by `d` on every side (negative shrinks).
    pub fn grow(&self, d: f32) -> Self {
        Self::new(self.left - d, self.top - d, self.right + d, self.bottom + d)
    }

    fn offset(&self, dx: f32, dy: f32) -> Self {
        Self::new(
            self.left + dx,
            self.top + dy,
            self.right + dx,
            self.bottom + dy,
        )
    }
}

/// Coverage values (0 to 255) of a drawn shape, for example a text string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mask {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
}

/// Premultiplied canvas, one `u32` per pixel as 0xAARRGGBB.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Canvas {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u32>,
}

/// Signed distance from a point to a rounded rectangle (negative inside).
fn sdf_rrect(px: f32, py: f32, r: RectF, radius: f32) -> f32 {
    let (cx, cy) = ((r.left + r.right) * 0.5, (r.top + r.bottom) * 0.5);
    let radius = radius.min(r.width().min(r.height()) * 0.5).max(0.0);
    let (hx, hy) = (r.width() * 0.5 - radius, r.height() * 0.5 - radius);
    let (qx, qy) = ((px - cx).abs() - hx, (py - cy).abs() - hy);
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    outside + qx.max(qy).min(0.0) - radius
}

impl Canvas {
    /// A fully transparent canvas.
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            pixels: vec![0; width * height],
        }
    }

    /// The pixel at a position as straight (r, g, b, a), or None outside.
    pub fn get(&self, x: usize, y: usize) -> Option<(u8, u8, u8, u8)> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let p = self.pixels[y * self.width + x];
        let a = (p >> 24) as u8;
        let un = |c: u32| -> u8 {
            if a == 0 {
                0
            } else {
                ((c as f32 * 255.0 / a as f32).round().min(255.0)) as u8
            }
        };
        Some((un((p >> 16) & 255), un((p >> 8) & 255), un(p & 255), a))
    }

    /// Composites a colour with the given coverage over one pixel.
    fn blend(&mut self, x: usize, y: usize, color: Color, coverage: f32) {
        let a = (color.a as f32 / 255.0) * coverage.clamp(0.0, 1.0);
        if a <= 0.0 {
            return;
        }
        let dst = self.pixels[y * self.width + x];
        let inv = 1.0 - a;
        let ch =
            |c: u8, d: u32| -> u32 { ((c as f32 * a) + d as f32 * inv).round().min(255.0) as u32 };
        let na = ((a * 255.0) + (dst >> 24) as f32 * inv).round().min(255.0) as u32;
        let nr = ch(color.r, (dst >> 16) & 255);
        let ng = ch(color.g, (dst >> 8) & 255);
        let nb = ch(color.b, dst & 255);
        self.pixels[y * self.width + x] = (na << 24) | (nr << 16) | (ng << 8) | nb;
    }

    /// Runs `coverage` over the pixels of a box and blends the colour.
    fn paint(&mut self, area: RectF, color: Color, coverage: impl Fn(f32, f32) -> f32) {
        let x0 = (area.left.floor().max(0.0)) as usize;
        let y0 = (area.top.floor().max(0.0)) as usize;
        let x1 = (area.right.ceil().max(0.0) as usize).min(self.width);
        let y1 = (area.bottom.ceil().max(0.0) as usize).min(self.height);
        for y in y0..y1 {
            for x in x0..x1 {
                let c = coverage(x as f32 + 0.5, y as f32 + 0.5);
                if c > 0.0 {
                    self.blend(x, y, color, c);
                }
            }
        }
    }

    /// Fills a rounded rectangle with anti-aliased edges.
    pub fn fill_rrect(&mut self, rect: RectF, radius: f32, color: Color) {
        self.paint(rect.grow(1.0), color, |x, y| {
            (0.5 - sdf_rrect(x, y, rect, radius)).clamp(0.0, 1.0)
        });
    }

    /// Fills the part of `cell` that lies inside the rounded rectangle `clip`.
    pub fn fill_rect_in_rrect(&mut self, cell: RectF, clip: RectF, radius: f32, color: Color) {
        self.paint(cell.grow(1.0), color, |x, y| {
            let inside_cell = (0.5 - sdf_rrect(x, y, cell, 0.0)).clamp(0.0, 1.0);
            let inside_clip = (0.5 - sdf_rrect(x, y, clip, radius)).clamp(0.0, 1.0);
            inside_cell * inside_clip
        });
    }

    /// Draws a border of the given width on the inside of a rounded rectangle.
    pub fn stroke_rrect(&mut self, rect: RectF, radius: f32, width: f32, color: Color) {
        self.paint(rect.grow(1.0), color, |x, y| {
            let d = sdf_rrect(x, y, rect, radius);
            (0.5 - ((d + width * 0.5).abs() - width * 0.5)).clamp(0.0, 1.0)
        });
    }

    /// Draws a ring outside a rounded rectangle, `width` thick, for a focus glow.
    pub fn glow_rrect(&mut self, rect: RectF, radius: f32, width: f32, color: Color) {
        self.paint(rect.grow(width + 1.0), color, |x, y| {
            let d = sdf_rrect(x, y, rect, radius);
            let outer = (0.5 - (d - width)).clamp(0.0, 1.0);
            let inner = (0.5 - d).clamp(0.0, 1.0);
            (outer - inner).max(0.0)
        });
    }

    /// Draws a soft shadow under a rounded rectangle: the shape moved down by
    /// `dy`, blurred over about `blur` pixels. It is never drawn inside the
    /// shape, so a translucent card keeps its own colour.
    pub fn shadow_rrect(&mut self, rect: RectF, radius: f32, dy: f32, blur: f32, color: Color) {
        let moved = rect.offset(0.0, dy);
        let spread = blur * 1.6;
        let k = (blur * 0.35).max(0.5);
        self.paint(moved.grow(spread), color, |x, y| {
            let hidden = (0.5 - sdf_rrect(x, y, rect, radius)).clamp(0.0, 1.0);
            let d = sdf_rrect(x, y, moved, radius);
            let falloff = 1.0 / (1.0 + (d / k).exp());
            falloff * (1.0 - hidden)
        });
    }

    /// Fills the whole canvas with a rounded frame: `fill` inside, a `border`
    /// pixels wide ring of `stroke` along the edge, transparent outside the
    /// rounded corners. Only the corners are computed per pixel, so a large
    /// canvas is filled quickly.
    pub fn fill_frame(&mut self, radius: f32, border: f32, fill: Color, stroke: Color) {
        let (w, h) = (self.width, self.height);
        if w == 0 || h == 0 {
            return;
        }
        let rect = RectF::new(0.0, 0.0, w as f32, h as f32);
        let r = radius.min(w.min(h) as f32 * 0.5).max(0.0);
        let corner = (r.ceil() as usize + 1).min(w / 2).min(h / 2);
        let edge = (border.ceil() as usize).max(1);
        let premul = |c: Color, cover: f32| -> u32 {
            let a = (c.a as f32 / 255.0) * cover.clamp(0.0, 1.0);
            let ch = |v: u8| (v as f32 * a).round() as u32;
            (((a * 255.0).round() as u32) << 24) | (ch(c.r) << 16) | (ch(c.g) << 8) | ch(c.b)
        };
        let fill_px = premul(fill, 1.0);
        let stroke_px = premul(stroke, 1.0);
        for y in 0..h {
            let in_corner_rows = y < corner || y >= h - corner;
            for x in 0..w {
                let in_corner = in_corner_rows && (x < corner || x >= w - corner);
                let px = if in_corner {
                    let d = sdf_rrect(x as f32 + 0.5, y as f32 + 0.5, rect, r);
                    let inside = (0.5 - d).clamp(0.0, 1.0);
                    if inside <= 0.0 {
                        0
                    } else {
                        let ring =
                            (0.5 - ((d + border * 0.5).abs() - border * 0.5)).clamp(0.0, 1.0);
                        let s = ring.min(inside);
                        let f = (inside - s).max(0.0);
                        // composite stroke over fill, both with their coverage
                        let a_s = (stroke.a as f32 / 255.0) * s;
                        let a_f = (fill.a as f32 / 255.0) * f;
                        let a = a_s + a_f * (1.0 - a_s);
                        let mix = |cs: u8, cf: u8| -> u32 {
                            (cs as f32 * a_s + cf as f32 * a_f * (1.0 - a_s))
                                .round()
                                .min(255.0) as u32
                        };
                        (((a * 255.0).round().min(255.0) as u32) << 24)
                            | (mix(stroke.r, fill.r) << 16)
                            | (mix(stroke.g, fill.g) << 8)
                            | mix(stroke.b, fill.b)
                    }
                } else if x < edge || x >= w - edge || y < edge || y >= h - edge {
                    stroke_px
                } else {
                    fill_px
                };
                self.pixels[y * w + x] = px;
            }
        }
    }

    /// Draws an arc of a ring: centre (cx, cy), `radius` to the middle of the
    /// stroke, `width` thick, from `start` over `sweep` radians clockwise
    /// (screen coordinates, 0 points right). A sweep of a full turn or more
    /// draws the whole ring.
    #[allow(clippy::too_many_arguments)]
    pub fn arc(
        &mut self,
        cx: f32,
        cy: f32,
        radius: f32,
        width: f32,
        start: f32,
        sweep: f32,
        color: Color,
    ) {
        let tau = std::f32::consts::TAU;
        let full = sweep >= tau;
        let start = start.rem_euclid(tau);
        let area = RectF::new(cx - radius, cy - radius, cx + radius, cy + radius).grow(width + 1.0);
        self.paint(area, color, |x, y| {
            let (dx, dy) = (x - cx, y - cy);
            let d = (dx * dx + dy * dy).sqrt();
            let ring = (0.5 - ((d - radius).abs() - width * 0.5)).clamp(0.0, 1.0);
            if ring <= 0.0 || full {
                return ring;
            }
            let a = (dy.atan2(dx) - start).rem_euclid(tau);
            // distance in pixels to the nearer end of the arc, inside positive
            let inside = if a <= sweep {
                a.min(sweep - a)
            } else {
                -((a - sweep).min(tau - a))
            };
            ring * (0.5 + inside * radius).clamp(0.0, 1.0)
        });
    }

    /// Draws a coverage mask with its top left corner at (x, y).
    pub fn draw_mask(&mut self, mask: &Mask, x: i32, y: i32, color: Color) {
        for my in 0..mask.height {
            let cy = y + my as i32;
            if cy < 0 || cy as usize >= self.height {
                continue;
            }
            for mx in 0..mask.width {
                let cx = x + mx as i32;
                if cx < 0 || cx as usize >= self.width {
                    continue;
                }
                let c = mask.data[my * mask.width + mx];
                if c > 0 {
                    self.blend(cx as usize, cy as usize, color, c as f32 / 255.0);
                }
            }
        }
    }

    /// Composites another premultiplied canvas over this one with its top
    /// left corner at (x, y), scaled by `opacity` (0 to 1).
    pub fn draw_canvas(&mut self, src: &Canvas, x: i32, y: i32, opacity: f32) {
        let o = opacity.clamp(0.0, 1.0);
        if o <= 0.0 {
            return;
        }
        for sy in 0..src.height {
            let cy = y + sy as i32;
            if cy < 0 || cy as usize >= self.height {
                continue;
            }
            for sx in 0..src.width {
                let cx = x + sx as i32;
                if cx < 0 || cx as usize >= self.width {
                    continue;
                }
                let s = src.pixels[sy * src.width + sx];
                if s == 0 {
                    continue;
                }
                let ch = |shift: u32| ((s >> shift) & 255) as f32 * o;
                let (sa, sr, sg, sb) = (ch(24), ch(16), ch(8), ch(0));
                let i = cy as usize * self.width + cx as usize;
                let d = self.pixels[i];
                let inv = 1.0 - sa / 255.0;
                let mix = |v: f32, shift: u32| -> u32 {
                    (v + ((d >> shift) & 255) as f32 * inv).round().min(255.0) as u32
                };
                self.pixels[i] =
                    (mix(sa, 24) << 24) | (mix(sr, 16) << 16) | (mix(sg, 8) << 8) | mix(sb, 0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_canvas_composites_over_another_with_its_opacity() {
        let mut src = Canvas::new(2, 1);
        src.fill_rrect(RectF::new(0.0, 0.0, 2.0, 1.0), 0.0, Color::rgb(200, 0, 0));
        let mut dst = Canvas::new(4, 1);
        dst.draw_canvas(&src, 1, 0, 1.0);
        assert_eq!(dst.get(0, 0), Some((0, 0, 0, 0)));
        assert_eq!(dst.get(1, 0), Some((200, 0, 0, 255)));
        let mut half = Canvas::new(1, 1);
        half.draw_canvas(&src, 0, 0, 0.5);
        let (r, _, _, a) = half.get(0, 0).unwrap();
        assert!(
            (126..=129).contains(&a) && (198..=201).contains(&r),
            "{a} {r}"
        );
        half.draw_canvas(&src, -5, 0, 1.0);
        assert_eq!(
            half.get(0, 0).unwrap().3,
            a,
            "outside the canvas draws nothing"
        );
    }

    #[test]
    fn filled_rrect_is_opaque_inside_clear_outside_and_soft_on_the_edge() {
        let mut c = Canvas::new(40, 30);
        c.fill_rrect(
            RectF::new(5.0, 5.0, 35.0, 25.0),
            6.0,
            Color::rgb(10, 127, 112),
        );
        assert_eq!(c.get(20, 15), Some((10, 127, 112, 255)));
        assert_eq!(c.get(1, 1), Some((0, 0, 0, 0)));
        // The corner pixel is cut by the radius.
        let corner = c.get(5, 5).unwrap();
        assert!(corner.3 < 128, "corner alpha {}", corner.3);
        // A straight edge is crisp.
        assert_eq!(c.get(20, 5).unwrap().3, 255);
        assert_eq!(c.get(20, 4).unwrap().3, 0);
    }

    #[test]
    fn translucent_colour_composites_over_what_is_below() {
        let mut c = Canvas::new(10, 10);
        c.fill_rrect(
            RectF::new(0.0, 0.0, 10.0, 10.0),
            0.0,
            Color::rgb(255, 255, 255),
        );
        c.fill_rrect(
            RectF::new(0.0, 0.0, 10.0, 10.0),
            0.0,
            Color::rgba(0, 0, 0, 128),
        );
        let p = c.get(5, 5).unwrap();
        assert_eq!(p.3, 255);
        assert!((p.0 as i32 - 127).abs() <= 2, "{p:?}");
    }

    #[test]
    fn stroke_is_a_ring_on_the_inside_edge() {
        let mut c = Canvas::new(40, 40);
        c.stroke_rrect(
            RectF::new(4.0, 4.0, 36.0, 36.0),
            6.0,
            2.0,
            Color::rgb(0, 0, 255),
        );
        assert_eq!(c.get(20, 4).unwrap().3, 255);
        assert_eq!(c.get(20, 5).unwrap().3, 255);
        assert_eq!(c.get(20, 8).unwrap().3, 0);
        assert_eq!(c.get(20, 3).unwrap().3, 0);
    }

    #[test]
    fn glow_is_outside_the_shape_only() {
        let mut c = Canvas::new(60, 60);
        c.glow_rrect(
            RectF::new(15.0, 15.0, 45.0, 45.0),
            6.0,
            4.0,
            Color::rgb(0, 200, 180),
        );
        assert_eq!(c.get(30, 30).unwrap().3, 0);
        assert_eq!(c.get(30, 13).unwrap().3, 255);
        assert_eq!(c.get(30, 5).unwrap().3, 0);
    }

    #[test]
    fn shadow_is_dark_below_the_card_and_absent_under_it() {
        let mut c = Canvas::new(80, 80);
        let card = RectF::new(20.0, 20.0, 60.0, 50.0);
        c.shadow_rrect(card, 8.0, 6.0, 10.0, Color::rgba(0, 0, 0, 120));
        assert_eq!(
            c.get(40, 35).unwrap().3,
            0,
            "no shadow under the card itself"
        );
        let below = c.get(40, 54).unwrap().3;
        let far = c.get(40, 75).unwrap().3;
        assert!(below > 20, "below {below}");
        assert!(far < below / 2, "far {far} below {below}");
    }

    #[test]
    fn clipped_cell_follows_the_box_corner() {
        let mut c = Canvas::new(60, 40);
        let boxr = RectF::new(4.0, 4.0, 56.0, 36.0);
        let cell = RectF::new(4.0, 4.0, 30.0, 20.0);
        c.fill_rect_in_rrect(cell, boxr, 8.0, Color::rgb(0, 128, 112));
        assert_eq!(c.get(20, 12).unwrap().3, 255);
        assert!(c.get(4, 4).unwrap().3 < 40, "corner stays cut");
        assert_eq!(c.get(40, 12).unwrap().3, 0, "outside the cell");
    }

    #[test]
    fn mask_is_drawn_with_its_coverage() {
        let mut c = Canvas::new(8, 8);
        let mask = Mask {
            width: 2,
            height: 1,
            data: vec![255, 64],
        };
        c.draw_mask(&mask, 3, 4, Color::rgb(255, 255, 255));
        assert_eq!(c.get(3, 4).unwrap().3, 255);
        let half = c.get(4, 4).unwrap().3;
        assert!((half as i32 - 64).abs() <= 1);
        // Out of range positions are ignored.
        c.draw_mask(&mask, -1, -1, Color::rgb(1, 2, 3));
        c.draw_mask(&mask, 7, 7, Color::rgb(1, 2, 3));
    }

    #[test]
    fn faded_scales_alpha() {
        assert_eq!(Color::rgb(1, 2, 3).faded(0.5).a, 128);
        assert_eq!(Color::rgb(1, 2, 3).faded(2.0).a, 255);
    }
    #[test]
    fn arc_covers_its_sweep_only() {
        let mut c = Canvas::new(40, 40);
        // from the top (-90 degrees) a half turn clockwise: the right half
        let half = std::f32::consts::PI;
        c.arc(
            20.0,
            20.0,
            10.0,
            2.0,
            -half / 2.0,
            half,
            Color::rgb(0, 0, 0),
        );
        assert_eq!(c.get(29, 19).unwrap().3, 255, "right side");
        assert_eq!(c.get(9, 20).unwrap().3, 0, "left side");
        assert_eq!(c.get(20, 20).unwrap().3, 0, "centre");
        let mut full = Canvas::new(40, 40);
        full.arc(20.0, 20.0, 10.0, 2.0, 0.0, 7.0, Color::rgb(0, 0, 0));
        assert_eq!(full.get(10, 19).unwrap().3, 255);
    }

    #[test]
    fn frame_has_a_border_a_soft_fill_and_cut_corners() {
        let mut c = Canvas::new(200, 120);
        c.fill_frame(
            12.0,
            2.0,
            Color::rgba(10, 127, 112, 46),
            Color::rgb(10, 127, 112),
        );
        assert_eq!(c.get(100, 0), Some((10, 127, 112, 255)));
        assert_eq!(c.get(100, 1).unwrap().3, 255);
        let inner = c.get(100, 60).unwrap();
        assert_eq!(inner.3, 46);
        assert_eq!(c.get(0, 0).unwrap().3, 0, "corner is cut");
        assert_eq!(c.get(199, 119).unwrap().3, 0, "corner is cut");
        assert_eq!(c.get(0, 60).unwrap().3, 255, "left border");
    }
}
