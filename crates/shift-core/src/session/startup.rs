//! Own only the quoted path of this copy in the current user's Run key.
use std::os::windows::ffi::OsStrExt;
use windows::{
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS},
        System::Registry::*,
    },
    core::{PCWSTR, w},
};

const KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const APP: PCWSTR = w!("ShiftApp");
fn command() -> Result<Vec<u16>, String> {
    let path = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut text = vec![34];
    text.extend(path.as_os_str().encode_wide());
    text.extend([34, 0]);
    if text.len() > 260 {
        return Err("Для автозапуска нужен более короткий путь к ShiftApp.".into());
    }
    Ok(text)
}
fn owns(expected: &[u16], actual: &[u16]) -> Result<bool, String> {
    if expected == actual {
        Ok(true)
    } else {
        Err("Автозапуск занят другой копией ShiftApp. Сначала отключи его в той копии.".into())
    }
}

pub(super) fn enabled() -> Result<bool, String> {
    let mut data = [0u16; 512];
    let mut size = size_of_val(&data) as u32;
    // SAFETY: both names are constant terminated strings, size is the writable capacity in bytes.
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            KEY,
            APP,
            RRF_RT_REG_SZ,
            None,
            Some(data.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    match rc {
        ERROR_FILE_NOT_FOUND => Ok(false),
        ERROR_SUCCESS => owns(&command()?, &data[..size as usize / 2]),
        _ => Err("Не удалось проверить автозапуск Windows.".into()),
    }
}
pub(super) fn change(on: bool, isolated: bool) -> Result<bool, String> {
    if isolated {
        return Err("В тестовой копии автозапуск отключён.".into());
    }
    if enabled()? == on {
        return Ok(on);
    }
    let text = command()?;
    // SAFETY: checked ownership above, and text is the current executable only,
    // quoted and terminated with a UTF-16 NUL. No command is taken from the panel.
    let result = unsafe {
        if on {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                KEY,
                APP,
                REG_SZ.0,
                Some(text.as_ptr().cast()),
                size_of_val(text.as_slice()) as u32,
            )
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, KEY, APP)
        }
    };
    if result != ERROR_SUCCESS || enabled()? != on {
        return Err("Windows не подтвердила изменение автозапуска.".into());
    }
    Ok(on)
}

#[test]
fn never_modifies_another_copy_or_the_real_key_from_tests() {
    assert!(change(true, true).is_err());
    assert!(change(false, true).is_err());
    assert!(owns(&[65, 0], &[66, 0]).is_err());
    assert!(owns(&[65, 0], &[65, 0]).unwrap());
}
