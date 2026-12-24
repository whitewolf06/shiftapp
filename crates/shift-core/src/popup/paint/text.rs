//! GDI may return binary glyphs for small fonts even with ANTIALIASED_QUALITY.
//! Supersample one line of white text, then blend its coverage into the frame.
use super::{
    dib::{Dib, Selected},
    raster::{Canvas, mix},
};
use std::sync::OnceLock;
use windows::{
    Win32::{
        Foundation::{COLORREF, RECT},
        Graphics::Gdi::*,
    },
    core::{HSTRING, Owned},
};

#[derive(Clone, Copy)]
pub(super) enum Style {
    Title,
    Body,
    Hint,
    Numeric,
}

pub(super) struct Text<'a> {
    canvas: Canvas<'a>,
    mask: Dib,
    stride: usize,
    samples: usize,
    fonts: [Owned<HFONT>; 4],
}

fn font(face: &str, px: i32, weight: i32) -> Option<Owned<HFONT>> {
    // SAFETY: CreateFontW copies the face name and transfers the new font to us.
    unsafe {
        let handle = CreateFontW(
            -px,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_TT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            ANTIALIASED_QUALITY,
            0,
            &HSTRING::from(face),
        );
        if handle.is_invalid() {
            None
        } else {
            Some(Owned::new(handle))
        }
    }
}

fn family(dc: HDC) -> &'static str {
    static FACE: OnceLock<&'static str> = OnceLock::new();
    FACE.get_or_init(|| {
        for face in ["Gavia Sans Medium", "Legato Sans Medium"] {
            let Some(f) = font(face, 14, 400) else {
                continue;
            };
            let Some(_selected) = Selected::new(dc, *f) else {
                continue;
            };
            let mut actual = [0; 32];
            // SAFETY: this thread owns the DC and the writable name buffer.
            let count = unsafe { GetTextFaceW(dc, Some(&mut actual)) };
            if count > 0
                && String::from_utf16_lossy(&actual)
                    .trim_end_matches('\0')
                    .eq_ignore_ascii_case(face)
            {
                return face;
            }
        }
        "Segoe UI"
    })
}

impl<'a> Text<'a> {
    pub fn create(target: HDC, canvas: Canvas<'a>) -> Option<Self> {
        let scale = canvas.scale;
        // At higher DPI the destination itself provides more samples per glyph.
        let samples = if scale < 1.75 { 4 } else { 2 };
        let stride = canvas.width * samples;
        let height = (26. * scale).ceil() as usize * samples;
        let mask = Dib::new(target, stride as i32, height as i32)?;
        let dc = mask.dc();
        // SAFETY: the mask owns the DC for the entire frame.
        unsafe {
            if SetBkMode(dc, TRANSPARENT) == 0 {
                return None;
            }
            SetTextColor(dc, COLORREF(0xffffff));
        }
        let face = family(dc);
        let bold = face.strip_suffix(" Medium").unwrap_or(face);
        let make = |size: f32, weight| {
            font(
                if weight == 700 { bold } else { face },
                (size * scale * samples as f32).round() as i32,
                weight,
            )
        };
        Some(Self {
            canvas,
            mask,
            stride,
            samples,
            fonts: [
                make(18., 700)?,
                make(13.5, 500)?,
                make(12.5, 500)?,
                make(14., 700)?,
            ],
        })
    }

    /// Logical left, right and vertical center. Reversed extent right-aligns numbers.
    pub fn label(&mut self, value: &str, bounds: [i32; 3], ink: u32, style: Style) -> Option<()> {
        let align = if bounds[1] < bounds[0] {
            DT_RIGHT
        } else {
            DT_LEFT
        };
        self.aligned(value, bounds, ink, style, align)
    }

    pub fn center(&mut self, value: &str, bounds: [i32; 3], ink: u32) -> Option<()> {
        self.aligned(value, bounds, ink, Style::Numeric, DT_CENTER)
    }

    fn aligned(
        &mut self,
        value: &str,
        bounds: [i32; 3],
        ink: u32,
        style: Style,
        align: DRAW_TEXT_FORMAT,
    ) -> Option<()> {
        if value.is_empty() {
            return Some(());
        }
        let [a, b, y] = bounds;
        let px = |v: i32| (v as f32 * self.canvas.scale).round() as usize;
        let (left, right, top, bottom) = (px(a.min(b)), px(a.max(b)), px(y - 13), px(y + 13));
        if right > self.canvas.width || bottom * self.canvas.width > self.canvas.pixels.len() {
            return None;
        }
        let mut rect = RECT {
            right: ((right - left) * self.samples) as i32,
            bottom: ((bottom - top) * self.samples) as i32,
            ..Default::default()
        };
        let mut text: Vec<u16> = value.encode_utf16().collect();
        let dc = self.mask.dc();
        let _selected = Selected::new(dc, *self.fonts[style as usize])?;
        let flags = DT_SINGLELINE | DT_NOPREFIX | DT_VCENTER | DT_END_ELLIPSIS | align;
        // SAFETY: DrawTextW clips to the cleared area of this private mask.
        // The text and bounds outlive the draw. DT_MODIFYSTRING is absent.
        unsafe {
            if !PatBlt(dc, 0, 0, rect.right, rect.bottom, BLACKNESS).as_bool()
                || DrawTextW(dc, &mut text, &mut rect, flags) == 0
            {
                return None;
            }
        }
        let mask = self.mask.pixels()?;
        let w = self.canvas.width;
        for (src, row) in mask
            .chunks_exact(self.samples * self.stride)
            .zip(self.canvas.pixels[top * w..bottom * w].chunks_exact_mut(w))
        {
            let dst = &mut row[left..right];
            if self.samples == 4 {
                composite::<4>(src, self.stride, dst, ink);
            } else {
                composite::<2>(src, self.stride, dst, ink);
            }
        }
        Some(())
    }
}

fn composite<const N: usize>(mask: &[u32], stride: usize, dst: &mut [u32], ink: u32) {
    let area = (N * N * 255) as f32;
    for (x, pixel) in dst.iter_mut().enumerate() {
        let mut sum = 0u32;
        for y in 0..N {
            let offset = y * stride + x * N;
            for s in &mask[offset..offset + N] {
                sum += s & 255;
            }
        }
        if sum > 0 {
            *pixel = mix(*pixel, ink, sum as f32 / area)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn small_labels_have_graded_edges_at_each_scale() {
        let _fonts = crate::popup::theme::Fonts::load();
        for scale in [1., 1.25, 1.5, 2.] {
            let width = (160. * scale) as usize;
            let mut pixels = vec![0; width * (32. * scale) as usize];
            for style in [Style::Hint, Style::Body] {
                pixels.fill(0);
                let canvas = Canvas {
                    pixels: &mut pixels,
                    width,
                    scale,
                };
                let mut text = Text::create(HDC::default(), canvas).unwrap();
                text.label("ShiftApp · ОЗУ", [8, 152, 16], 0xffffff, style)
                    .unwrap();
                let shades: HashSet<_> = pixels.iter().copied().collect();
                // Even with font smoothing disabled globally, a 2×2 mask can
                // yield five shades and a 4×4 mask can yield seventeen.
                let minimum = if scale < 1.75 { 8 } else { 4 };
                assert!(shades.len() >= minimum, "binary text at {scale}x");
                assert!(
                    shades
                        .iter()
                        .all(|rgb| rgb & 255 == rgb >> 8 & 255 && rgb & 255 == rgb >> 16 & 255)
                );
            }
        }
    }
}
