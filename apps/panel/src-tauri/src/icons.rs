//! Only the panel reads icon resources, on its blocking pool. The renderer
//! can request the catalog but cannot supply a filename to the extractor.
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::Value;
use std::{collections::HashMap, sync::Mutex};
use windows::{
    Win32::{
        Graphics::Gdi::*,
        UI::{Shell::ExtractIconExW, WindowsAndMessaging::*},
    },
    core::{HSTRING, Owned},
};

const SIZE: i32 = 48;
const LIMIT: usize = 128;

#[derive(Default)]
struct Paths {
    live: Vec<String>,
    saved: Vec<String>,
}

#[derive(Default)]
pub struct Catalog {
    paths: Mutex<Paths>,
    cache: Mutex<HashMap<String, Option<String>>>,
}

impl Catalog {
    pub fn observe(&self, listing: bool, reply: &Value) {
        let rows = if listing {
            reply
        } else {
            &reply["apps"]["rules"]
        };
        let Some(rows) = rows.as_array() else { return };
        let mut paths = self.paths.lock().unwrap();
        let slot = if listing {
            &mut paths.live
        } else {
            &mut paths.saved
        };
        let names = rows.iter().filter_map(|r| r["path"].as_str()).take(LIMIT);
        if !names.clone().eq(slot.iter().map(String::as_str)) {
            *slot = names.map(str::to_owned).collect();
        }
    }

    pub fn images(&self) -> Value {
        let wanted: Vec<_> = {
            let paths = self.paths.lock().unwrap();
            paths.saved.iter().chain(&paths.live).cloned().collect()
        };
        // Never block status updates on disk reads. Drop entries that left the catalog.
        let mut cache = self.cache.lock().unwrap();
        cache.retain(|key, _| wanted.contains(key));
        let mut output = serde_json::Map::new();
        for path in wanted {
            if let Some(url) = cache.entry(path.clone()).or_insert_with(|| extract(&path)) {
                output.insert(path, Value::String(url.clone()));
            }
        }
        Value::Object(output)
    }
}

fn extract(path: &str) -> Option<String> {
    let bytes = path.as_bytes();
    if !matches!(bytes, [b'A'..=b'Z' | b'a'..=b'z', b':', b'\\', ..])
        || path.contains('\0')
        || !path.to_ascii_lowercase().ends_with(".exe")
    {
        return None;
    }
    let mut handle = HICON::default();
    // SAFETY: the file is read as a resource, not launched. The output has
    // space for one large icon, owned by this call until DestroyIcon.
    let icon = unsafe {
        if ExtractIconExW(&HSTRING::from(path), 0, Some(&mut handle), None, 1) != 1
            || handle.is_invalid()
        {
            return None;
        }
        Owned::new(handle)
    };
    let mut rgba = draw(*icon, 0)?;
    let white = draw(*icon, 255)?;
    for (pixel, light) in rgba.chunks_exact_mut(4).zip(white.chunks_exact(4)) {
        // Two backgrounds also recover transparency for legacy AND-mask icons.
        let alpha = 255 - light[0].saturating_sub(pixel[0]);
        pixel.swap(0, 2);
        for c in &mut pixel[..3] {
            *c = if alpha == 0 {
                0
            } else {
                ((u32::from(*c) * 255 + u32::from(alpha) / 2) / u32::from(alpha)).min(255) as u8
            };
        }
        pixel[3] = alpha;
    }
    let mut data = Vec::new();
    let mut encoder = png::Encoder::new(&mut data, SIZE as u32, SIZE as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    encoder.write_header().ok()?.write_image_data(&rgba).ok()?;
    Some(format!("data:image/png;base64,{}", STANDARD.encode(data)))
}

fn draw(icon: HICON, background: u8) -> Option<Vec<u8>> {
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: SIZE,
            biHeight: -SIZE,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = std::ptr::null_mut();
    // SAFETY: top-down, DWORD-aligned 32-bit DIB, owned until after the
    // copy. Flush GDI before CPU reads. Always restore and release the DC.
    unsafe {
        let bmp =
            Owned::new(CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut pixels, None, 0).ok()?);
        let pixels = pixels.cast::<u8>();
        if pixels.is_null() {
            return None;
        }
        let len = (SIZE * SIZE * 4) as usize;
        pixels.write_bytes(background, len);
        let dc = CreateCompatibleDC(None);
        if dc.is_invalid() {
            return None;
        }
        let old = SelectObject(dc, (*bmp).into());
        let ok = !old.is_invalid()
            && DrawIconEx(dc, 0, 0, icon, SIZE, SIZE, 0, None, DI_NORMAL).is_ok()
            && GdiFlush().as_bool();
        if !old.is_invalid() {
            SelectObject(dc, old);
        }
        let _ = DeleteDC(dc);
        ok.then(|| std::slice::from_raw_parts(pixels, len).to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn live_and_saved_only_with_independent_cache_entries() {
        let catalog = Catalog::default();
        let exe = format!(
            r"{}\System32\notepad.exe",
            std::env::var("SystemRoot").unwrap()
        );
        assert_eq!(catalog.images(), json!({}));
        catalog.observe(false, &json!({"apps":{"rules":[{"path":exe}]}}));
        let images = catalog.images();
        let data = images[&exe]
            .as_str()
            .unwrap()
            .strip_prefix("data:image/png;base64,")
            .unwrap();
        let bytes = STANDARD.decode(data).unwrap();
        let mut decoder = png::Decoder::new(bytes.as_slice()).read_info().unwrap();
        let mut rgba = vec![0; decoder.output_buffer_size()];
        let frame = decoder.next_frame(&mut rgba).unwrap();
        assert_eq!((frame.width, frame.height), (48, 48));
        assert!(rgba.chunks_exact(4).any(|p| p[3] != 0));
        assert!(rgba.chunks_exact(4).any(|p| p[3] == 0));
        catalog.observe(
            true,
            &json!([{"path":exe},{"path":r"C:\Missing\notepad.exe"}]),
        );
        catalog.observe(false, &json!({"apps":{"rules":[]}}));
        assert_eq!(catalog.images(), images);
        catalog.observe(true, &json!([]));
        assert_eq!(catalog.images(), json!({}));
        assert!(catalog.cache.lock().unwrap().is_empty());
        assert!(extract(r"\\server\app.exe").is_none());
        assert!(extract(r"C:\readme.txt").is_none());
    }
}
