use serde_json::Value;
use windows::{
    Win32::{Foundation::HWND, UI::Controls::Dialogs::*},
    core::{PWSTR, w},
};

pub(super) fn choose(owner: isize) -> Result<Value, String> {
    let mut buffer = vec![0u16; 32768];
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: HWND(owner as *mut _),
        lpstrFile: PWSTR(buffer.as_mut_ptr()),
        nMaxFile: buffer.len() as u32,
        lpstrTitle: w!("Выбери исполняемый файл игры"),
        lpstrFilter: w!("Приложения (*.exe)\0*.exe\0"),
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER,
        ..Default::default()
    };
    // SAFETY: the owner is the requesting panel HWND. Both terminated strings
    // and the writable buffer outlive this synchronous dialog. Nothing is executed.
    if unsafe { GetOpenFileNameW(&mut dialog) }.as_bool() {
        let end = buffer
            .iter()
            .position(|&c| c == 0)
            .ok_or("Путь слишком длинный.")?;
        let path = String::from_utf16(&buffer[..end]).map_err(|e| e.to_string())?;
        return Ok(Value::String(path));
    }
    // SAFETY: query the last dialog error on the same thread; zero means cancellation.
    if unsafe { CommDlgExtendedError() }.0 == 0 {
        Ok(Value::Null)
    } else {
        Err("Не удалось открыть список файлов.".into())
    }
}
