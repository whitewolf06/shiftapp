//! One immutable bitmap per incident. Extra rows store hover and pressed
//! states so moving the mouse never rasterizes a glyph or allocates a font.
use super::{
    DARK, LIGHT, Palette,
    dib::{self, Dib},
    glyph::{self, Glyph, icon},
    raster::{Canvas, mix},
    text::{Style::*, Text},
};
use windows::Win32::Graphics::Gdi::*;

pub const SIZE: [i32; 2] = [472, 292];
#[cfg(test)]
pub(crate) fn capture(h: windows::Win32::Foundation::HWND, done: impl FnOnce(i32, i32, &[u32])) {
    use windows::Win32::{Foundation::*, UI::WindowsAndMessaging::*};
    let mut area = RECT::default();
    // SAFETY: only the hidden test window on this thread receives WM_PRINT.
    // Print into a private buffer, never read pixels from the desktop.
    unsafe {
        GetWindowRect(h, &mut area).unwrap();
    }
    let (width, height) = (area.right - area.left, area.bottom - area.top);
    let mut bitmap = Dib::new(HDC::default(), width, height).unwrap();
    unsafe {
        SendMessageW(
            h,
            WM_PRINT,
            Some(WPARAM(bitmap.dc().0 as usize)),
            Some(LPARAM(
                (PRF_NONCLIENT | PRF_CLIENT | PRF_CHILDREN | PRF_ERASEBKGND) as isize,
            )),
        );
    }
    done(width, height, bitmap.pixels().unwrap());
}
pub const CLOSE: [i32; 4] = [424, 16, 32, 32];
pub const FEEDBACK: [i32; 4] = [164, 232, 144, 38];
pub const FEEDBACK_LABEL: &str = "Есть подлагивания";
pub fn buttons(feedback: bool) -> [[i32; 4]; 2] {
    if feedback {
        [[22, 232, 134, 38], [316, 232, 134, 38]]
    } else {
        [[22, 232, 192, 38], [224, 232, 226, 38]]
    }
}
const STRIP: i32 = 44;

pub struct Card {
    pub light: bool,
    pub game: bool,
    pub context: &'static str,
    pub title: &'static str,
    pub lines: [String; 2],
    pub metrics: [String; 4],
    pub signals: [bool; 4],
    pub primary: &'static str,
    pub feedback: bool,
    pub secondary: &'static str,
}

pub struct Artwork {
    frame: Dib,
    dpi: u32,
    pub feedback: bool,
}
pub fn px(dpi: u32, value: i32) -> i32 {
    (value * dpi as i32 + 48) / 96
}

impl Artwork {
    pub fn prepare(card: &Card, dpi: u32) -> Option<Self> {
        let _fonts = crate::popup::theme::Fonts::load();
        let palette = if card.light { &LIGHT } else { &DARK };
        let mode = if card.game {
            palette.game
        } else {
            palette.work
        };
        let scene = Scene {
            card,
            palette,
            mode,
        };
        let target = Dib::new(HDC::default(), 1, 1)?;
        let frame = dib::sized(
            target.dc(),
            dpi,
            [SIZE[0], SIZE[1] + 3 * STRIP],
            |canvas| scene.paint(canvas),
            |text| scene.labels(text),
        )?;
        Some(Self {
            frame,
            dpi,
            feedback: card.feedback,
        })
    }

    pub fn copy(&self, dc: HDC, rect: [i32; 4], state: i32) -> bool {
        let [x, y, w, h] = rect;
        let source = if state == 0 {
            y
        } else if rect == CLOSE {
            SIZE[1] + 2 * STRIP + 2
        } else {
            SIZE[1] + (state - 1) * STRIP + 2
        };
        let scale = |n| px(self.dpi, n);
        // SAFETY: caller supplies a live window or button DC. The thread-local
        // bitmap is immutable and selected for the duration of this blit.
        unsafe {
            BitBlt(
                dc,
                0,
                0,
                scale(x + w) - scale(x),
                scale(y + h) - scale(y),
                Some(self.frame.dc()),
                scale(x),
                scale(source),
                SRCCOPY,
            )
            .is_ok()
        }
    }
}

struct Scene<'a> {
    card: &'a Card,
    palette: &'a Palette,
    mode: u32,
}
impl Scene<'_> {
    fn paint(&self, c: &mut Canvas) {
        let p = self.palette;
        let [w, h] = SIZE;
        let edge = mix(p.border, p.panel, 0.3);
        c.pixels.fill(p.panel);
        c.panel([0., 0., w as f32, h as f32], 16., p.border, p.panel);
        glyph::logo(c, self.mode, p.ram);
        c.panel(
            [318., 18., 92., 28.],
            14.,
            mix(p.panel, self.mode, 0.26),
            mix(p.panel, self.mode, 0.08),
        );
        icon(
            c,
            if self.card.game {
                Glyph::Pad
            } else {
                Glyph::Case
            },
            [337., 32.],
            self.mode,
        );
        c.rect([22., 60., 428., 1.], 0., edge);
        c.panel([22., 150., 428., 66.], 11., edge, p.bg);
        for (i, g) in [Glyph::Cpu, Glyph::Memory, Glyph::Disk, Glyph::Pulse]
            .into_iter()
            .enumerate()
        {
            let x = 22. + i as f32 * 107.;
            if i > 0 {
                c.rect([x, 164., 1., 38.], 0., edge);
            }
            icon(
                c,
                g,
                [x + 20., 170.],
                if self.card.signals[i] {
                    self.mode
                } else {
                    p.muted
                },
            );
        }
        icon(c, Glyph::Close, [440., 32.], p.muted);
        let hot = (h + 2 * STRIP + 2) as f32;
        c.rect([424., hot, 32., 32.], 8., p.hover);
        icon(c, Glyph::Close, [440., hot + 16.], p.text);
        let [secondary, primary] = buttons(self.card.feedback);
        for state in 0..3 {
            let strip = (h + (state - 1) * STRIP + 2) as f32;
            let y = if state == 0 {
                secondary[1] as f32
            } else {
                strip
            };
            let background = [p.panel, p.hover, p.bg][state as usize];
            let border = if state == 0 { p.border } else { self.mode };
            c.panel(
                [secondary[0] as f32, y, secondary[2] as f32, 38.],
                9.,
                border,
                background,
            );
            if self.card.feedback {
                c.panel(
                    [FEEDBACK[0] as f32, y, FEEDBACK[2] as f32, 38.],
                    9.,
                    border,
                    background,
                );
            }
            c.rect(
                [primary[0] as f32, y, primary[2] as f32, 38.],
                9.,
                match state {
                    1 => mix(self.mode, p.text, 0.14),
                    2 => mix(self.mode, p.bg, 0.17),
                    _ => self.mode,
                },
            );
        }
    }

    fn labels(&self, t: &mut Text) -> Option<()> {
        let p = self.palette;
        let v = self.card;
        t.label("ShiftApp", [52, 117, 32], p.text, Numeric)?;
        t.label(v.context, [128, 310, 32], p.muted, Hint)?;
        t.center(
            if v.game { "Игра" } else { "Работа" },
            [347, 402, 32],
            self.mode,
        )?;
        t.label(v.title, [22, 450, 86], p.text, Title)?;
        for (i, line) in v.lines.iter().enumerate() {
            t.label(line, [22, 450, 111 + 19 * i as i32], p.muted, Body)?;
        }
        for (i, label) in ["CPU", "Свободно", "Диск C:", "Отклик"]
            .into_iter()
            .enumerate()
        {
            let x = 22 + 107 * i as i32;
            let alert = v.signals[i];
            t.label(
                label,
                [x + 33, x + 104, 170],
                if alert { self.mode } else { p.muted },
                Hint,
            )?;
            t.label(
                &v.metrics[i],
                [x + 13, x + 104, 195],
                if alert { self.mode } else { p.text },
                Numeric,
            )?;
        }
        let [secondary, primary] = buttons(v.feedback);
        for y in [232, SIZE[1] + 2, SIZE[1] + STRIP + 2] {
            let span = |[x, _, w, _]: [i32; 4]| [x + 4, x + w - 4, y + 19];
            t.center(v.secondary, span(secondary), p.text)?;
            t.center(v.primary, span(primary), p.bg)?;
            if v.feedback {
                t.center(FEEDBACK_LABEL, span(FEEDBACK), p.text)?;
            }
        }
        Some(())
    }
}
