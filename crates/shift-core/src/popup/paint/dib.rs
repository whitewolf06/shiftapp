//! Per-frame GDI memory DC. Release the bitmap and all fonts before returning.
use std::{ptr, sync::OnceLock};
use windows::{
    Win32::{
        Foundation::{COLORREF, RECT},
        Graphics::Gdi::*,
    },
    core::{HSTRING, Owned},
};

use super::{HEIGHT, WIDTH, raster::Canvas};

struct Dc(HDC);

impl Drop for Dc {
    fn drop(&mut self) {
        // SAFETY: only a private CreateCompatibleDC is stored here.
        unsafe {
            let _ = DeleteDC(self.0);
        }
    }
}

struct Selected(HDC, HGDIOBJ);

impl Selected {
    fn new(dc: HDC, item: impl Into<HGDIOBJ>) -> Option<Self> {
        // SAFETY: all callers keep the DC and object alive until this guard drops.
        let old = unsafe { SelectObject(dc, item.into()) };
        (!old.is_invalid()).then(|| Self(dc, old))
    }
}

impl Drop for Selected {
    fn drop(&mut self) {
        // SAFETY: the old object remains owned by the DC or its caller.
        unsafe {
            let _ = SelectObject(self.0, self.1);
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum Style {
    Title,
    Body,
    Hint,
    Numeric,
}

pub(super) struct Text {
    dc: HDC,
    scale: f32,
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

impl Text {
    fn create(dc: HDC, scale: f32) -> Option<Self> {
        let face = family(dc);
        let bold = face.strip_suffix(" Medium").unwrap_or(face);
        let make = |size: f32, weight| {
            font(
                if weight == 700 { bold } else { face },
                (size * scale).round() as i32,
                weight,
            )
        };
        Some(Self {
            dc,
            scale,
            fonts: [
                make(18., 700)?,
                make(13.5, 500)?,
                make(12.5, 500)?,
                make(14., 700)?,
            ],
        })
    }

    /// Logical left, right and vertical center. A reversed extent right-aligns
    /// numerical values against their track.
    pub fn label(&self, value: &str, bounds: [i32; 3], ink: u32, style: Style) -> Option<()> {
        if value.is_empty() {
            return Some(());
        }
        let [a, b, y] = bounds;
        let px = |v: i32| (v as f32 * self.scale).round() as i32;
        let mut rect = RECT {
            left: px(a.min(b)),
            right: px(a.max(b)),
            top: px(y - 13),
            bottom: px(y + 13),
        };
        let mut text: Vec<u16> = value.encode_utf16().collect();
        let rgb = COLORREF(ink.swap_bytes() >> 8);
        let _selected = Selected::new(self.dc, *self.fonts[style as usize])?;
        let align = if b < a { DT_RIGHT } else { DT_LEFT };
        let flags = DT_SINGLELINE | DT_NOPREFIX | DT_VCENTER | DT_END_ELLIPSIS | align;
        // SAFETY: text and bounds outlive the draw. DT_MODIFYSTRING is absent.
        unsafe {
            SetTextColor(self.dc, rgb);
            (DrawTextW(self.dc, &mut text, &mut rect, flags) != 0).then_some(())
        }
    }
}

pub(super) fn render(
    target: HDC,
    dpi: u32,
    background: impl FnOnce(&mut Canvas),
    text: impl FnOnce(&Text) -> Option<()>,
) -> Option<()> {
    if target.is_invalid() || !(48..=768).contains(&dpi) {
        return None;
    }
    let px = |n: i32| (n * dpi as i32 + 48) / 96;
    let scale = dpi as f32 / 96.;
    let (w, h) = (px(WIDTH), px(HEIGHT));
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut raw = ptr::null_mut();
    // SAFETY: target belongs to the paint caller. The GDI objects are private
    // and the selected bitmap guard is destroyed before the bitmap and DC.
    unsafe {
        let handle = CreateCompatibleDC(Some(target));
        if handle.is_invalid() {
            return None;
        }
        let dc = Dc(handle);
        let bitmap = Owned::new(
            CreateDIBSection(Some(dc.0), &info, DIB_RGB_COLORS, &mut raw, None, 0).ok()?,
        );
        if raw.is_null() {
            return None;
        }
        // Top-down BI_RGB32 has width * 4 stride. The buffer is not selected
        // into GDI until all software writes and exclusive borrows have ended.
        let len = (w * h) as usize;
        ptr::write_bytes(raw.cast::<u32>(), 0, len);
        let pixels = std::slice::from_raw_parts_mut(raw.cast::<u32>(), len);
        background(&mut Canvas {
            pixels,
            width: w as usize,
            scale,
        });
        let _selected = Selected::new(dc.0, *bitmap)?;
        if SetBkMode(dc.0, TRANSPARENT) == 0 {
            return None;
        }
        text(&Text::create(dc.0, scale)?)?;
        BitBlt(target, 0, 0, w, h, Some(dc.0), 0, 0, SRCCOPY).ok()
    }
}
