use super::*;
use crate::popup::timer::Key::*;

impl Frame<'_> {
    pub(super) fn timer_surface(&self, c: &mut Canvas) {
        let p = self.palette;
        let timer = &self.view.timer;
        let active = timer.status.active;
        let accent = if active { self.mode } else { p.muted };
        let card = if active {
            mix(p.bg, accent, 0.07)
        } else {
            p.bg
        };
        c.panel([19., 57., 314., 66.], 11., mix(p.panel, accent, 0.3), card);
        icon(c, Glyph::Cup, [40., 79.], accent);
        c.rect([19., 328., 314., 1.], 0., p.border);
        for (item, bounds) in timer.controls() {
            let rect = bounds.map(|n| n as f32);
            match item {
                Item::Timer(Apply) => c.panel(
                    rect,
                    8.,
                    mix(p.bg, self.mode, 0.5),
                    mix(p.bg, self.mode, 0.14),
                ),
                Item::Timer(Back) | Item::Close => {}
                _ => c.panel(rect, 8., p.border, p.bg),
            }
            self.button(c, item, rect);
            match item {
                Item::Timer(Back) => icon(c, Glyph::Back, [31., 30.], p.muted),
                Item::Close => icon(c, Glyph::Close, [318., 30.], p.muted),
                _ => {}
            }
        }
    }

    pub(super) fn timer_labels(&self, t: &mut Text) -> Option<()> {
        let p = self.palette;
        let timer = &self.view.timer;
        let state = &timer.status;
        let timed = state.remaining_seconds.is_some();
        t.label("Не засыпать", [54, 298, 31], p.text, Title)?;
        let summary = match &state.until_local {
            Some(time) => format!("До {time}"),
            None if state.active => "До отмены".into(),
            None => "Таймер выключен".into(),
        };
        t.label(&summary, [59, 254, 79], p.text, Numeric)?;
        if timed {
            t.label(&state.countdown(), [317, 210, 79], self.mode, Numeric)?;
        }
        t.label("Экран может погаснуть", [34, 325, 103], p.muted, Hint)?;
        t.label(
            if timed {
                "Продлить на"
            } else {
                "Включить на"
            },
            [20, 330, 141],
            p.muted,
            Hint,
        )?;
        t.label("Задать время окончания", [20, 330, 224], p.muted, Hint)?;
        let hint = timer
            .error
            .unwrap_or("Введи 4 цифры или используй шаг 15 минут");
        t.label(
            hint,
            [20, 333, 304],
            if timer.error.is_some() {
                p.work
            } else {
                p.muted
            },
            Hint,
        )?;
        for (item, [x, y, w, h]) in timer.controls() {
            let Item::Timer(key) = item else { continue };
            let value = match key {
                Hours(n, _) => match n {
                    1 => "1 час",
                    3 => "3 часа",
                    _ => "6 часов",
                },
                Clock => &timer.time(),
                Earlier => "−",
                Later => "+",
                Apply => "Применить",
                Forever => "До отмены",
                Stop => "Выключить",
                Back => continue,
            };
            let ink = if key == Apply { self.mode } else { p.text };
            t.center(value, [x, x + w, y + h / 2], self.ink(item, ink))?;
        }
        Some(())
    }
}
