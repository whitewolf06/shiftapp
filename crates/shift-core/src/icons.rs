use std::{mem::size_of, ptr};
use windows::{
    Win32::{
        Graphics::Gdi::{
            BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateDIBSection, DIB_RGB_COLORS,
        },
        UI::WindowsAndMessaging::{
            CreateIconIndirect, GetSystemMetrics, HICON, ICONINFO, SM_CXSMICON,
        },
    },
    core::Owned,
};

// Owned<HICON> calls DestroyIcon, including when the second icon fails to load.
pub struct Icons {
    work: Owned<HICON>,
    game: Owned<HICON>,
}

impl Icons {
    pub fn new() -> Result<Self, String> {
        // SAFETY: the small-icon metric takes no pointers. Bound the raster allocation.
        let size = unsafe { GetSystemMetrics(SM_CXSMICON) }.clamp(16, 256) as usize;
        Ok(Self {
            work: create_icon(size, false)?,
            game: create_icon(size, true)?,
        })
    }

    /// Borrowed for notification-area calls only. Ownership stays here.
    pub fn get(&self, active: bool) -> HICON {
        if active { *self.game } else { *self.work }
    }
}

fn create_icon(size: usize, active: bool) -> Result<Owned<HICON>, String> {
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size as i32,
            biHeight: -(size as i32), // top-down, tightly packed BGRA
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits = ptr::null_mut();
    // SAFETY: the header and output pointer are live for the call. With no section
    // supplied, the new bitmap owns its pixel storage until Owned calls DeleteObject.
    let color = unsafe {
        Owned::new(
            CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)
                .map_err(|error| format!("CreateDIBSection: {error}"))?,
        )
    };
    if bits.is_null() {
        return Err("CreateDIBSection: null pixel buffer".into());
    }

    // CreateBitmap expects monochrome scanlines padded to a WORD boundary.
    let stride = size.div_ceil(16) * 2;
    let mut mask_bits = vec![0u8; stride * size];
    for y in 0..size {
        for x in 0..size {
            let pixel = render_pixel(x, y, size, active);
            if pixel[3] == 0 {
                mask_bits[y * stride + x / 8] |= 0x80 >> (x % 8);
            }
            // SAFETY: the live 32-bit DIB holds size * size four-byte pixels.
            // Each pixel is written exactly once before any GDI use.
            unsafe { bits.cast::<[u8; 4]>().add(y * size + x).write(pixel) };
        }
    }
    // SAFETY: the padded mask remains alive for this copy. Owned takes the only
    // reference to the new GDI bitmap and ignores null handles on drop.
    let mask = unsafe {
        Owned::new(CreateBitmap(
            size as i32,
            size as i32,
            1,
            1,
            Some(mask_bits.as_ptr().cast()),
        ))
    };
    if mask.is_invalid() {
        return Err("CreateBitmap: invalid icon mask".into());
    }
    let icon = ICONINFO {
        fIcon: true.into(),
        hbmMask: *mask,
        hbmColor: *color,
        ..Default::default()
    };
    // SAFETY: CreateIconIndirect copies both live bitmaps. The returned icon
    // is private and can be destroyed independently of these temporary bitmaps.
    unsafe {
        CreateIconIndirect(&icon)
            .map(|handle| Owned::new(handle))
            .map_err(|error| format!("CreateIconIndirect: {error}"))
    }
}

// Glyphs in a 16-unit square. The stem and inner corners align to pixel
// boundaries at the smallest common tray size.
const SHIFT: &[(f32, f32)] = &[
    (8.0, 2.0),
    (14.0, 8.0),
    (14.0, 9.0),
    (10.0, 9.0),
    (10.0, 13.0),
    (6.0, 13.0),
    (6.0, 9.0),
    (2.0, 9.0),
    (2.0, 8.0),
];
const BOLT: &[(f32, f32)] = &[
    (7.5, 2.0),
    (12.5, 2.0),
    (9.0, 7.0),
    (13.0, 7.0),
    (5.0, 14.5),
    (7.0, 9.0),
    (3.0, 9.0),
];

fn inside(glyph: &[(f32, f32)], x: f32, y: f32) -> bool {
    let mut hit = false;
    let (mut ax, mut ay) = glyph[glyph.len() - 1];
    for &(bx, by) in glyph {
        if (ay > y) != (by > y) && x < ax + (y - ay) * (bx - ax) / (by - ay) {
            hit = !hit;
        }
        (ax, ay) = (bx, by);
    }
    hit
}

fn render_pixel(col: usize, row: usize, size: usize, active: bool) -> [u8; 4] {
    let glyph = if active { BOLT } else { SHIFT };
    let scale = 16.0 / size as f32;
    let mut bgra = [0u16; 4];
    for sy in 0..4 {
        for sx in 0..4 {
            let x = (col as f32 + (sx as f32 + 0.5) / 4.0) * scale;
            let y = (row as f32 + (sy as f32 + 0.5) / 4.0) * scale;
            let dx = x - x.clamp(4.0, 12.0);
            let dy = y - y.clamp(4.0, 12.0);
            if dx * dx + dy * dy > 16.0 {
                continue;
            }
            let t = y / 16.0;
            let [r, g, b] = if inside(glyph, x, y) {
                [10, 26, 38]
            } else if active {
                [255, (186.0 - 70.0 * t) as u16, (78.0 - 45.0 * t) as u16]
            } else {
                [
                    (88.0 - 64.0 * t) as u16,
                    (245.0 - 43.0 * t) as u16,
                    (224.0 - 36.0 * t) as u16,
                ]
            };
            bgra[0] += b;
            bgra[1] += g;
            bgra[2] += r;
            bgra[3] += 255;
        }
    }
    // Including transparent samples as zero yields premultiplied alpha.
    bgra.map(|sum| ((sum + 8) / 16) as u8)
}

#[cfg(test)]
mod tests {
    use super::render_pixel;

    #[test]
    fn tray_icons_have_transparent_corners_and_distinct_silhouettes() {
        let ink = [38, 26, 10, 255]; // BGRA, as stored in the DIB.
        for game in [false, true] {
            assert_eq!(render_pixel(0, 0, 16, game), [0; 4]);
            assert_eq!(render_pixel(8, 7, 16, game), ink);
            let edge = render_pixel(1, 0, 16, game);
            assert!((1..255).contains(&edge[3]));
            assert!(edge[..3].iter().all(|&channel| channel <= edge[3]));
        }
        assert_eq!(render_pixel(10, 2, 16, true), ink);
        assert_ne!(render_pixel(10, 2, 16, false), ink);
    }
}
