//! Private, top-down 32-bit GDI surfaces. Only a completed frame can be reused.
use super::{HEIGHT, WIDTH, raster::Canvas, text::Text};
use std::ptr;
use windows::{Win32::Graphics::Gdi::*, core::Owned};

struct Dc(HDC);

impl Drop for Dc {
    fn drop(&mut self) {
        // SAFETY: only a private CreateCompatibleDC is stored here.
        unsafe {
            let _ = DeleteDC(self.0);
        }
    }
}

pub(super) struct Selected(HDC, HGDIOBJ);

impl Selected {
    pub(super) fn new(dc: HDC, item: impl Into<HGDIOBJ>) -> Option<Self> {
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

pub(super) struct Dib {
    // The selection guard must restore the old object before bitmap and DC drop.
    _selected: Selected,
    _bitmap: Owned<HBITMAP>,
    dc: Dc,
    data: *mut u32,
    len: usize,
}

impl Dib {
    pub(super) fn new(target: HDC, w: i32, h: i32) -> Option<Self> {
        let len = usize::try_from(w.checked_mul(h)?).ok()?;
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
        // SAFETY: the memory DC is private. The returned bitmap owns its pixel
        // allocation, with the dimensions and format specified below.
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
            let data = raw.cast::<u32>();
            ptr::write_bytes(data, 0, len);
            let selected = Selected::new(dc.0, *bitmap)?;
            Some(Self {
                _selected: selected,
                _bitmap: bitmap,
                dc,
                data,
                len,
            })
        }
    }

    pub(super) fn dc(&self) -> HDC {
        self.dc.0
    }

    pub(super) fn pixels(&mut self) -> Option<&mut [u32]> {
        // SAFETY: synchronize the thread's GDI writes before CPU access. BI_RGB32
        // rows have no padding. Only this thread draws into the private bitmap,
        // always outside the exclusive pixel borrow.
        unsafe {
            if !GdiFlush().as_bool() {
                return None;
            }
            Some(std::slice::from_raw_parts_mut(self.data, self.len))
        }
    }
}

pub(super) fn render(
    target: HDC,
    dpi: u32,
    background: impl FnOnce(&mut Canvas),
    text: impl FnOnce(&mut Text) -> Option<()>,
) -> Option<Dib> {
    sized(target, dpi, [WIDTH, HEIGHT], background, text)
}

pub(super) fn sized(
    target: HDC,
    dpi: u32,
    size: [i32; 2],
    background: impl FnOnce(&mut Canvas),
    text: impl FnOnce(&mut Text) -> Option<()>,
) -> Option<Dib> {
    if target.is_invalid() || !(48..=768).contains(&dpi) {
        return None;
    }
    let px = |n: i32| (n * dpi as i32 + 48) / 96;
    let scale = dpi as f32 / 96.;
    let [w, h] = size.map(px);
    let mut frame = Dib::new(target, w, h)?;
    let mut canvas = Canvas {
        pixels: frame.pixels()?,
        width: w as usize,
        scale,
    };
    background(&mut canvas);
    text(&mut Text::create(target, canvas)?)?;
    Some(frame)
}

pub(super) fn present(target: HDC, frame: &Dib, dpi: u32) -> bool {
    let px = |n: i32| (n * dpi as i32 + 48) / 96;
    let (w, h) = (px(WIDTH), px(HEIGHT));
    // SAFETY: the software writes have ended, and the caller's target and
    // the frame's selected DIB remain valid for the blit.
    unsafe { BitBlt(target, 0, 0, w, h, Some(frame.dc()), 0, 0, SRCCOPY).is_ok() }
}
