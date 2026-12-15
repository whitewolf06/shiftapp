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

// Top ribbon of docs/prototype/src/Brand.vue in its 32-unit viewBox.
// The second path is the first rotated by 180 degrees about the centre.
const RIBBON: &[(f32, f32)] = &[
    (2.0, 16.0),
    (13.0, 3.0),
    (13.5625, 2.5625),
    (14.25, 2.25),
    (15.0625, 2.0625),
    (16.0, 2.0),
    (27.0, 2.0),
    (18.0, 12.0),
    (14.0, 12.0),
    (5.0, 22.0),
];

const TURQUOISE: [u16; 3] = [0x53, 0xd4, 0xbe];
const STEEL: [u16; 3] = [0x87, 0xb7, 0xdc];
const COPPER: [u16; 3] = [0xf2, 0xa4, 0x6e];

fn inside(x: f32, y: f32) -> bool {
    let mut hit = false;
    let (mut ax, mut ay) = RIBBON[RIBBON.len() - 1];
    for &(bx, by) in RIBBON {
        if (ay > y) != (by > y) && x < ax + (y - ay) * (bx - ax) / (by - ay) {
            hit = !hit;
        }
        (ax, ay) = (bx, by);
    }
    hit
}

fn render_pixel(col: usize, row: usize, size: usize, active: bool) -> [u8; 4] {
    let (top, bottom) = if active {
        (COPPER, TURQUOISE)
    } else {
        (TURQUOISE, STEEL)
    };
    let scale = 32.0 / size as f32;
    let mut bgra = [0u16; 4];
    for sy in 0..4 {
        for sx in 0..4 {
            let x = (col as f32 + (sx as f32 + 0.5) / 4.0) * scale;
            let y = (row as f32 + (sy as f32 + 0.5) / 4.0) * scale;
            let [r, g, b] = if inside(x, y) {
                top
            } else if inside(32.0 - x, 32.0 - y) {
                bottom
            } else {
                // A half-pixel shadow at 16px keeps the bright ribbons legible
                // against a light taskbar without filling the gap between them.
                if inside(x, y - 1.0) || inside(32.0 - x, 33.0 - y) {
                    bgra[3] += 110;
                }
                continue;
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
    fn tray_modes_use_the_two_prototype_ribbons_at_smallest_size() {
        let turquoise = [0xbe, 0xd4, 0x53, 255];
        assert_eq!(render_pixel(8, 3, 16, false), turquoise);
        assert_eq!(render_pixel(7, 12, 16, false), [0xdc, 0xb7, 0x87, 255]);
        assert_eq!(render_pixel(8, 3, 16, true), [0x6e, 0xa4, 0xf2, 255]);
        assert_eq!(render_pixel(7, 12, 16, true), turquoise);
    }

    #[test]
    fn icon_edges_are_antialiased_with_premultiplied_alpha() {
        for size in [16, 20, 24, 32] {
            for game in [false, true] {
                assert_eq!(render_pixel(0, 0, size, game), [0; 4]);
                assert_eq!(render_pixel(size / 2, size / 2, size, game), [0; 4]);
                let mut partial = false;
                for y in 0..size {
                    for x in 0..size {
                        let pixel = render_pixel(x, y, size, game);
                        partial |= (1..255).contains(&pixel[3]);
                        assert!(pixel[..3].iter().all(|&channel| channel <= pixel[3]));
                    }
                }
                assert!(partial);
            }
        }
    }
}
