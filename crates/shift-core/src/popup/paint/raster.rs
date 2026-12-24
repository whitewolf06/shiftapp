//! Small, clipped vector primitives in 96-DPI coordinates. Colors are 0x00RRGGBB.
pub(super) struct Canvas<'a> {
    pub pixels: &'a mut [u32],
    pub width: usize,
    pub scale: f32,
}

pub(super) fn mix(bg: u32, fg: u32, fraction: f32) -> u32 {
    let alpha = (fraction.clamp(0., 1.) * 256.).round() as u32;
    let channel = |mask| ((bg & mask) * (256 - alpha) + (fg & mask) * alpha) >> 8 & mask;
    channel(0xff00ff) | channel(0x00ff00)
}

impl Canvas<'_> {
    /// A single bulk fill plus the one-DIP perimeter. Even at 200% scaling
    /// only pixels along the rounded edge need coverage calculations.
    pub fn frame(&mut self, radius: f32, edge: u32, panel: u32) {
        self.pixels.fill(panel);
        let height = self.pixels.len() / self.width;
        let r = radius * self.scale;
        let half = self.scale * 0.5;
        for (index, row) in self.pixels.chunks_exact_mut(self.width).enumerate() {
            let y = index.min(height - 1 - index) as f32 + 0.5;
            let dy = (r - y).max(0.);
            let span = if y <= self.scale + 0.5 {
                self.width
            } else {
                r.ceil() as usize
            };
            for x in 0..span.min(self.width.div_ceil(2)) {
                let dx = (r - (x as f32 + 0.5)).max(0.);
                let depth = r - (dx * dx + dy * dy).sqrt();
                let color = mix(panel, edge, 0.5 + half - (depth - half).abs());
                row[x] = color;
                row[self.width - 1 - x] = color;
            }
        }
    }

    /// The distance function is negative inside the shape. One physical pixel
    /// of linear coverage softens only the edge, at any supported DPI.
    pub fn shape(&mut self, edges: [f32; 4], ink: u32, distance: impl Fn(f32, f32) -> f32) {
        let scale = self.scale;
        let height = self.pixels.len() / self.width;
        let [left, top, right, bottom] = edges.map(|v| v * scale);
        let left = ((left - 0.5) as usize).min(self.width);
        let right = ((right + 1.5) as usize).min(self.width);
        let top = ((top - 0.5) as usize).min(height);
        let bottom = ((bottom + 1.5) as usize).min(height);
        if left >= right {
            return;
        }
        let step = scale.recip();
        for y in top..bottom {
            let start = y * self.width;
            let row = &mut self.pixels[start + left..start + right];
            let cy = (y as f32 + 0.5) * step;
            for (col, px) in row.iter_mut().enumerate() {
                let cx = ((col + left) as f32 + 0.5) * step;
                let alpha = 0.5 - distance(cx, cy) * scale;
                if alpha >= 1. {
                    *px = ink;
                } else if alpha > 0. {
                    *px = mix(*px, ink, alpha);
                }
            }
        }
    }

    pub fn rect(&mut self, bounds: [f32; 4], radius: f32, ink: u32) {
        let [x, y, w, h] = bounds;
        if w <= 0. || h <= 0. {
            return;
        }
        let r = radius.min(w * 0.5).min(h * 0.5);
        let (cx, cy) = (x + w * 0.5, y + h * 0.5);
        self.shape([x, y, x + w, y + h], ink, |px, py| {
            let dx = (px - cx).abs() - (w * 0.5 - r);
            let dy = (py - cy).abs() - (h * 0.5 - r);
            if dx > 0. && dy > 0. {
                (dx * dx + dy * dy).sqrt() - r
            } else {
                dx.max(dy) - r
            }
        });
    }

    pub fn panel(&mut self, bounds: [f32; 4], radius: f32, border: u32, fill: u32) {
        self.rect(bounds, radius, border);
        let [x, y, w, h] = bounds;
        self.rect([x + 1., y + 1., w - 2., h - 2.], radius - 1., fill);
    }

    pub fn line(&mut self, points: [(f32, f32); 2], weight: f32, ink: u32) {
        let [(sx, sy), (ex, ey)] = points;
        let r = 0.5 * weight;
        let edges = [
            sx.min(ex) - r,
            sy.min(ey) - r,
            sx.max(ex) + r,
            sy.max(ey) + r,
        ];
        let (dx, dy) = (ex - sx, ey - sy);
        let inv = (dx * dx + dy * dy).max(0.001).recip();
        self.shape(edges, ink, |x, y| {
            let (u, v) = (x - sx, y - sy);
            let t = ((u * dx + v * dy) * inv).clamp(0., 1.);
            let (a, b) = (u - t * dx, v - t * dy);
            (a * a + b * b).sqrt() - r
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_remain_bgr_compatible_and_channel_accurate() {
        assert_eq!(mix(0xffffff, 0xffffff, 0.5), 0xffffff);
        assert_eq!(mix(0x0000ff, 0xff0000, 0.5), 0x7f007f);
        assert_eq!(mix(0x11161b, 0xf2a46e, 1.), 0xf2a46e);
    }

    #[test]
    fn clipped_and_fractional_rects_do_not_spill_into_other_rows() {
        let mut pixels = [0; 64];
        let mut c = Canvas {
            pixels: &mut pixels,
            width: 8,
            scale: 1.5,
        };
        c.rect([-1., 0., 2., 1.], 0., 0xffffff);
        c.rect([20., 0., 1., 8.], 0., 0xffffff);
        assert_eq!(pixels[0], 0xffffff);
        assert_eq!(pixels[1], 0x7f7f7f);
        assert_eq!(pixels[8], 0x7f7f7f);
        assert_eq!(pixels[2], 0);
        assert_eq!(pixels[63], 0);
    }
}
