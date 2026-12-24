use super::{Item, View};
#[cfg(test)]
mod tests;
use crate::{agent_hub::Dashboard, awake::Status};
use shift_core::agents::AwakeAction;
use windows::Win32::{System::SystemInformation::GetLocalTime, UI::Input::KeyboardAndMouse::*};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Key {
    Back,
    Hours(u32, bool),
    Earlier,
    Clock,
    Later,
    Apply,
    Forever,
    Stop,
}
use Key::*;

#[derive(Clone, Default, PartialEq, Eq)]
pub(super) struct Editor {
    pub open: bool,
    pub status: Status,
    pub error: Option<&'static str>,
    minute: u16,
    digits: String,
}

impl Status {
    pub fn countdown(&self) -> String {
        match self.remaining_seconds {
            Some(s) => format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60),
            None if self.active => "До отмены".into(),
            None => "Выкл.".into(),
        }
    }
}

impl Editor {
    fn reset_time(&mut self) {
        // SAFETY: GetLocalTime returns an owned SYSTEMTIME.
        let now = unsafe { GetLocalTime() };
        let (h, m) = self
            .status
            .until_local
            .as_deref()
            .and_then(crate::awake::hours)
            .unwrap_or(((now.wHour + 3) % 24, now.wMinute));
        self.minute = h * 60 + m;
        self.digits.clear();
    }

    pub fn controls(&self) -> [(Item, [i32; 4]); 11] {
        let extend = self.status.remaining_seconds.is_some();
        [
            (Item::Timer(Back), [14, 12, 35, 36]),
            (Item::Timer(Hours(1, extend)), [19, 158, 100, 42]),
            (Item::Timer(Hours(3, extend)), [126, 158, 100, 42]),
            (Item::Timer(Hours(6, extend)), [233, 158, 100, 42]),
            (Item::Timer(Earlier), [19, 241, 42, 42]),
            (Item::Timer(Clock), [68, 241, 86, 42]),
            (Item::Timer(Later), [161, 241, 42, 42]),
            (Item::Timer(Apply), [211, 241, 122, 42]),
            (Item::Timer(Forever), [19, 339, 314, 40]),
            (Item::Timer(Stop), [19, 387, 314, 40]),
            (Item::Close, [301, 13, 34, 34]),
        ]
    }

    pub fn hit(&self, x: i32, y: i32) -> Option<Item> {
        self.controls()
            .into_iter()
            .find_map(|(item, [a, b, w, h])| {
                ((a..a + w).contains(&x) && (b..b + h).contains(&y)).then_some(item)
            })
    }

    pub fn time(&self) -> String {
        if self.digits.is_empty() {
            return format!("{:02}:{:02}", self.minute / 60, self.minute % 60);
        }
        let value = format!("{:_<4}", self.digits);
        format!("{}:{}", &value[..2], &value[2..])
    }
}

impl View {
    pub fn timer_key(&mut self, code: u16) -> bool {
        if !self.timer.open {
            return false;
        }
        let timer = &mut self.timer;
        match VIRTUAL_KEY(code) {
            VK_ESCAPE => {
                timer.open = false;
                self.focus = Some(Item::Awake);
                self.hover = None;
                return true;
            }
            VK_BACK => {
                timer.digits.pop();
            }
            VK_LEFT | VK_RIGHT | VK_HOME | VK_END => {
                self.focus = Some(match VIRTUAL_KEY(code) {
                    VK_HOME => Item::Timer(Back),
                    VK_END => Item::Close,
                    _ => self.advance(code == VK_LEFT.0).unwrap_or(Item::Close),
                });
                self.hover = None;
                return true;
            }
            _ => {
                let digit = match code {
                    0x30..=0x39 => code - 0x30,
                    0x60..=0x69 => code - 0x60,
                    _ => return false,
                };
                if timer.digits.len() == 4 {
                    timer.digits.clear()
                }
                timer.digits.push((b'0' + digit as u8) as char);
            }
        }
        timer.error = None;
        self.focus = Some(Item::Timer(Clock));
        self.hover = None;
        true
    }

    pub fn use_timer(&mut self, item: Item, dashboard: &Dashboard) {
        let timer = &mut self.timer;
        timer.error = None;
        let step = match item {
            Item::Awake => {
                timer.reset_time();
                timer.open = true;
                self.focus = None;
                self.hover = None;
                return;
            }
            Item::Timer(key) => key,
            _ => return,
        };
        let action = match step {
            Back => {
                timer.open = false;
                self.hover = None;
                self.focus = Some(Item::Awake);
                return;
            }
            Hours(h, true) => AwakeAction::Extend { minutes: h * 60 },
            Hours(h, false) => AwakeAction::Start { minutes: h * 60 },
            Earlier | Later => {
                if let Some((h, m)) = crate::awake::hours(&timer.time()) {
                    timer.minute = h * 60 + m;
                }
                timer.minute = (timer.minute + if step == Earlier { 1425 } else { 15 }) % 1440;
                timer.digits.clear();
                return;
            }
            Clock => {
                self.focus = Some(item);
                return;
            }
            Apply => AwakeAction::Until { time: timer.time() },
            Forever => AwakeAction::Indefinite {},
            Stop => AwakeAction::Stop {},
        };
        match dashboard.change_awake(&action) {
            Ok(status) => {
                timer.status = status;
                timer.reset_time();
                self.focus = None;
                self.hover = None;
            }
            Err(e) => {
                timer.error = Some(match e {
                    "invalid_local_time" => "Введи время от 00:00 до 23:59",
                    "timer_limit" => "Можно задать до семи суток",
                    "no_active_timer" => "Таймер уже закончился",
                    _ => "Windows не приняла запрос",
                })
            }
        }
    }
}
