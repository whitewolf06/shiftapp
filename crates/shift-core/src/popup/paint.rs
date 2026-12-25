//! Native tray rendering uses the same two palettes as the main panel.
mod dib;
mod glyph;
mod raster;
pub(crate) mod relief;
#[cfg(test)]
mod tests;
mod text;
mod timer;

use super::{HEIGHT, Item, View, WIDTH};
use glyph::{Glyph, icon};
use raster::{Canvas, mix};
use std::cell::RefCell;
use text::{Style::*, Text};
use windows::Win32::Graphics::Gdi::HDC;

struct Palette {
    bg: u32,
    panel: u32,
    hover: u32,
    border: u32,
    text: u32,
    muted: u32,
    work: u32,
    game: u32,
    ram: u32,
}

const DARK: Palette = Palette {
    bg: 0x11161b,
    panel: 0x1a2026,
    hover: 0x2b353f,
    border: 0x38444f,
    text: 0xeef2f5,
    muted: 0xbfc9d2,
    work: 0xff9c55,
    game: 0x5adc92,
    ram: 0x87b7dc,
};

const LIGHT: Palette = Palette {
    bg: 0xf9fbfc,
    panel: 0xffffff,
    hover: 0xe2e9ef,
    border: 0xcfd8de,
    text: 0x18232e,
    muted: 0x455563,
    work: 0xab470b,
    game: 0x09763e,
    ram: 0x31658f,
};

struct Frame<'a> {
    view: &'a View,
    palette: &'static Palette,
    mode: u32,
}

// A fresh popup has no CPU delta yet. Reuse only its exact first frame.
// Timers, hover and keyboard focus never evict it. No GDI borrow across a blit.
thread_local! {
    static FIRST: RefCell<Option<(View, dib::Dib)>> = const { RefCell::new(None) };
}

pub(super) fn clear() {
    FIRST.take();
}

pub(super) fn draw(dc: HDC, view: &View) -> bool {
    let initial = view.cpu.is_none()
        && view.dpi <= 192
        && view.hover.is_none()
        && view.focus.is_none()
        && !view.opening
        && !view.busy;
    if initial
        && let Some((key, image)) = FIRST.take()
        && &key == view
        && dib::present(dc, &image, view.dpi)
    {
        FIRST.set(Some((key, image)));
        return true;
    }
    let palette = if view.light { &LIGHT } else { &DARK };
    let frame = Frame {
        view,
        palette,
        mode: if view.active {
            palette.game
        } else {
            palette.work
        },
    };
    let Some(image) = dib::render(dc, view.dpi, |c| frame.surface(c), |t| frame.labels(t)) else {
        return false;
    };
    let shown = dib::present(dc, &image, view.dpi);
    if initial && shown {
        FIRST.set(Some((view.clone(), image)));
    }
    shown
}

impl Frame<'_> {
    fn ink(&self, item: Item, color: u32) -> u32 {
        if self.view.enabled(item) {
            color
        } else {
            mix(self.palette.panel, color, 0.54)
        }
    }

    fn segment(&self, item: Item) -> u32 {
        if self.view.active == (item == Item::Game) {
            self.mode
        } else {
            self.ink(item, self.palette.muted)
        }
    }

    fn button(&self, c: &mut Canvas, item: Item, bounds: [f32; 4]) {
        let p = self.palette;
        let focused = self.view.focus == Some(item) && self.view.enabled(item);
        let hot = self.view.hover == Some(item) && self.view.enabled(item);
        let mode = matches!(item, Item::Work | Item::Game);
        let chosen = mode && (self.view.active == (item == Item::Game));
        let fill = if chosen {
            mix(p.bg, self.mode, if hot { 0.2 } else { 0.12 })
        } else if hot || focused {
            p.hover
        } else {
            return;
        };
        if chosen || focused {
            let edge = if focused {
                self.mode
            } else {
                mix(p.bg, self.mode, 0.35)
            };
            c.panel(bounds, 8., edge, fill)
        } else {
            c.rect(bounds, 8., fill)
        }
    }

    fn surface(&self, c: &mut Canvas) {
        let p = self.palette;
        let line = mix(p.panel, p.border, 0.65);
        c.frame(16., p.border, p.panel);
        if self.view.timer.open {
            return self.timer_surface(c);
        }
        glyph::logo(c, self.mode, p.ram);
        self.button(c, Item::More, [268., 13., 32., 34.]);
        self.button(c, Item::Close, [301., 13., 34., 34.]);
        icon(c, Glyph::More, [284., 30.], self.ink(Item::More, p.muted));
        icon(c, Glyph::Close, [318., 30.], p.muted);
        c.panel([19., 63., 314., 50.], 11., line, p.bg);
        self.button(c, Item::Work, [23., 68., 151., 40.]);
        self.button(c, Item::Game, [178., 68., 151., 40.]);
        icon(c, Glyph::Case, [72., 88.], self.segment(Item::Work));
        icon(c, Glyph::Pad, [233., 88.], self.segment(Item::Game));
        c.rect(
            [22., 130., 6., 6.],
            3.,
            if self.view.busy { p.muted } else { self.mode },
        );
        for (x, glyph, reading, color) in [
            (22., Glyph::Cpu, self.view.cpu, self.mode),
            (189., Glyph::Memory, self.view.ram, p.ram),
        ] {
            icon(c, glyph, [x + 7.5, 168.], p.muted);
            c.rect([x, 185., 142., 5.], 2.5, p.hover);
            if let Some(percent) = reading {
                c.rect(
                    [x, 185., 142. * percent.min(100) as f32 / 100., 5.],
                    2.5,
                    color,
                );
            }
        }
        for y in [203., 383.] {
            c.rect([14., y, 324., 1.], 0., line);
        }
        for (y, id, glyph) in [
            (231., Item::Projects, Glyph::Monitor),
            (271., Item::Group, Glyph::Folders),
            (311., Item::Review, Glyph::Clock),
            (351., Item::Awake, Glyph::Cup),
            (411., Item::Exit, Glyph::Power),
        ] {
            let ink = self.ink(id, p.muted);
            self.button(c, id, [14., y - 20., 324., 40.]);
            icon(c, glyph, [31., y], ink);
            if id != Item::Exit {
                let icon_end = if id == Item::Projects {
                    Glyph::Open
                } else {
                    Glyph::Chevron
                };
                icon(c, icon_end, [321., y], ink);
            }
        }
    }

    fn labels(&self, t: &mut Text) -> Option<()> {
        let p = self.palette;
        let v = self.view;
        if v.timer.open {
            return self.timer_labels(t);
        }
        t.label("ShiftApp", [53, 255, 32], p.text, Title)?;
        t.label("Работа", [89, 166, 88], self.segment(Item::Work), Numeric)?;
        t.label("Игра", [250, 319, 88], self.segment(Item::Game), Numeric)?;
        let message = if v.opening && !v.busy {
            "Открываем ShiftApp…"
        } else {
            &v.status
        };
        t.label(message, [36, 333, 133], p.muted, Hint)?;
        for (x, name, reading) in [(22, "CPU", v.cpu), (189, "ОЗУ", v.ram)] {
            t.label(name, [x + 21, x + 84, 168], p.muted, Hint)?;
            let value = reading.map_or_else(|| "—".to_owned(), |n| format!("{}%", n.min(100)));
            t.label(&value, [x + 142, x + 84, 168], p.text, Numeric)?;
        }
        t.label(
            "Открыть ShiftApp",
            [51, 307, 231],
            self.ink(Item::Projects, p.text),
            Body,
        )?;
        t.label(
            "Игровая группа",
            [51, 237, 271],
            self.ink(Item::Group, p.text),
            Body,
        )?;
        let count = if v.automatic {
            "Авто".to_string()
        } else if v.count > 0 {
            v.count.to_string()
        } else {
            "Нет".into()
        };
        t.label(
            &count,
            [302, 237, 271],
            self.ink(Item::Group, p.muted),
            Hint,
        )?;
        t.label(
            "Забытые серверы",
            [51, 307, 311],
            self.ink(Item::Review, p.text),
            Body,
        )?;
        t.label(
            "Не засыпать",
            [51, 205, 351],
            self.ink(Item::Awake, p.text),
            Body,
        )?;
        let timer = &v.timer.status;
        t.label(
            &timer.countdown(),
            [302, 206, 351],
            self.ink(Item::Awake, if timer.active { self.mode } else { p.muted }),
            Hint,
        )?;
        let exit = if v.active {
            "Вернуть приоритет и выйти"
        } else {
            "Выйти из ShiftApp"
        };
        t.label(exit, [51, 330, 411], self.ink(Item::Exit, p.muted), Body)
    }
}
