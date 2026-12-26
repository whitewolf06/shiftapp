//! System controls are also the high contrast and low resource fallback.
use super::*;

pub(super) fn create(
    instance: HINSTANCE,
    body: &str,
    ask: bool,
    manual: bool,
    feedback: bool,
) -> Option<Owned> {
    // SAFETY: the window and every control are owned by this dialog thread.
    unsafe {
        let scale = GetDpiForSystem() as i32;
        let px = |v: i32| v * scale / 96;
        let width = px(510);
        let height = px(262);
        let h = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            w!("ShiftApp.Relief"),
            w!("ShiftApp · Аварийный сброс"),
            WS_POPUP | WS_CAPTION | WS_SYSMENU,
            (GetSystemMetrics(SM_CXSCREEN) - width) / 2,
            (GetSystemMetrics(SM_CYSCREEN) - height) / 2,
            width,
            height,
            None,
            None,
            Some(instance),
            None,
        )
        .ok()?;
        let font = CreateFontW(
            -px(16),
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_TT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            ANTIALIASED_QUALITY,
            0,
            w!("Segoe UI"),
        );
        let owned = Owned(h, font);
        let control =
            |id: i32, label: &str, x: i32, y: i32, width: i32, height: i32| -> Option<()> {
                let (class, extra) = if id == 0 {
                    (w!("STATIC"), WINDOW_STYLE(0))
                } else {
                    (w!("BUTTON"), WS_TABSTOP)
                };
                let child = CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    class,
                    &HSTRING::from(label),
                    WS_VISIBLE | WS_CHILD | extra,
                    px(x),
                    px(y),
                    px(width),
                    px(height),
                    Some(h),
                    Some(HMENU(id as usize as *mut _)),
                    Some(instance),
                    None,
                )
                .ok()?;
                SendMessageW(
                    child,
                    WM_SETFONT,
                    Some(WPARAM(font.0 as usize)),
                    Some(LPARAM(0)),
                );
                Some(())
            };
        control(0, body, 18, 14, 462, 152)?;
        if !manual {
            control(
                CLOSE,
                if ask {
                    "Не сейчас"
                } else {
                    "Закрыть"
                },
                18,
                174,
                110,
                34,
            )?;
        }
        if feedback {
            control(DECLINE, "Отмена", 18, 174, 120, 34)?;
            control(REPORT_LAG, "Есть подлагивания", 148, 174, 152, 34)?;
            control(ACCEPT, "Сбросить нагрузку", 310, 174, 170, 34)?;
            return Some(owned);
        } else if manual {
            control(RELEASE, "Отменить сброс", 18, 174, 254, 34)?;
        } else if !ask {
            control(RELEASE, "Снять лимит", 138, 174, 134, 34)?;
        }
        control(
            ACCEPT,
            if ask {
                "Снизить нагрузку"
            } else {
                "Диагностика"
            },
            282,
            174,
            198,
            34,
        )?;
        Some(owned)
    }
}
