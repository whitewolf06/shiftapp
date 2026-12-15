use windows::Win32::{
    Foundation::HANDLE,
    Graphics::Gdi::{AddFontMemResourceEx, RemoveFontMemResourceEx},
    UI::{
        Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
        WindowsAndMessaging::*,
    },
};

pub(super) fn high_contrast() -> bool {
    let mut contrast = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    // SAFETY: the initialized high contrast structure is valid for the call.
    unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            contrast.cbSize,
            Some((&raw mut contrast).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok()
            && contrast.dwFlags.contains(HCF_HIGHCONTRASTON)
    }
}

pub(super) struct Theme {
    path: std::path::PathBuf,
    pub light: bool,
}

impl Theme {
    pub fn load(dir: &std::path::Path) -> Self {
        let path = dir.join("tray-theme.txt");
        let light = std::fs::read_to_string(&path).is_ok_and(|s| s.trim() == "light");
        Self { path, light }
    }

    pub fn switch(&mut self) -> Result<(), String> {
        let name = if self.light { "dark" } else { "light" };
        std::fs::write(&self.path, name)
            .map_err(|e| format!("Не удалось сохранить тему ShiftApp. {e}"))?;
        self.light = !self.light;
        Ok(())
    }
}

pub(super) struct Fonts(Vec<HANDLE>);
impl Fonts {
    pub fn load() -> Self {
        let data: [&'static [u8]; 2] = [
            include_bytes!("../../assets/fonts/Gavia-Medium.ttf"),
            include_bytes!("../../assets/fonts/Gavia-Bold.ttf"),
        ];
        let mut fonts = Vec::new();
        for bytes in data {
            let mut count = 0u32;
            // SAFETY: GDI copies this embedded font, never a user-selected file.
            // The private resource only exists inside this process.
            let h = unsafe {
                AddFontMemResourceEx(
                    bytes.as_ptr().cast(),
                    bytes.len() as u32,
                    None,
                    &raw mut count,
                )
            };
            if !h.is_invalid() {
                fonts.push(h)
            }
        }
        Self(fonts)
    }
}
impl Drop for Fonts {
    fn drop(&mut self) {
        for &font in &self.0 {
            // SAFETY: one removal per handle, after the final drawing operation.
            unsafe {
                let _ = RemoveFontMemResourceEx(font);
            }
        }
    }
}
