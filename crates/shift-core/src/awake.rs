//! One shared timer. Modes, agent sessions and the lifetime of the popup are independent.
mod clock;
mod power;
pub(crate) use clock::hours;

use serde::Serialize;
use shift_core::agents::AwakeAction;
use windows::Win32::System::SystemInformation::GetTickCount64;

#[derive(Clone, Debug, Default, Serialize, PartialEq, Eq)]
pub struct Status {
    pub active: bool,
    pub remaining_seconds: Option<u64>,
    pub until_local: Option<String>,
}

#[derive(Default)]
pub struct Timer {
    request: Option<power::Request>,
    end: Option<u64>,
}

fn now() -> u64 {
    // SAFETY: monotonic system uptime, independent of wall clock adjustments.
    unsafe { GetTickCount64() }
}

const MAX_MS: u64 = 7 * 24 * 60 * 60 * 1000;

fn plan(action: &AwakeAction, at: u64, end: Option<u64>) -> Result<Option<u64>, &'static str> {
    use AwakeAction::*;
    let duration = |minutes: u32| {
        let ms = u64::from(minutes) * 60_000;
        (1..=MAX_MS)
            .contains(&ms)
            .then_some(ms)
            .ok_or("invalid_minutes")
    };
    let deadline = match action {
        Stop {} | Indefinite {} => return Ok(None),
        Start { minutes } => at + duration(*minutes)?,
        Until { time } => at + clock::until(time).ok_or("invalid_local_time")?,
        Extend { minutes } => {
            end.filter(|&d| d > at).ok_or("no_active_timer")? + duration(*minutes)?
        }
    };
    if deadline - at > MAX_MS {
        return Err("timer_limit");
    }
    Ok(Some(deadline))
}

impl Timer {
    fn expire(&mut self, at: u64) {
        if self.end.is_some_and(|d| d <= at) {
            *self = Self::default();
        }
    }

    pub fn tick(&mut self) {
        if self.end.is_some() {
            self.expire(now());
        }
    }

    pub fn status(&mut self) -> Status {
        let at = now();
        self.expire(at);
        let remaining = self.end.map(|end| end - at);
        Status {
            active: self.request.is_some(),
            remaining_seconds: remaining.map(|ms| ms.div_ceil(1000)),
            until_local: remaining.and_then(clock::end),
        }
    }

    pub fn change(&mut self, action: &AwakeAction) -> Result<Status, &'static str> {
        let at = now();
        self.expire(at);
        if matches!(action, AwakeAction::Stop {}) {
            *self = Self::default();
        } else {
            let end = plan(action, at, self.end)?;
            if self.request.is_none() {
                self.request = Some(power::Request::acquire().map_err(|_| "power_request_failed")?);
            }
            self.end = end;
        }
        Ok(self.status())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use AwakeAction::*;

    #[test]
    fn extension_adds_to_existing_end_only() {
        let plus = Extend { minutes: 60 };
        let initial = plan(&Start { minutes: 180 }, 100, None).unwrap();
        assert_eq!(initial, Some(10_800_100));
        assert_eq!(plan(&plus, 1_000, initial), Ok(Some(14_400_100)));
        assert!(plan(&plus, 1, None).is_err());
        assert!(plan(&plus, 10_800_100, initial).is_err());
        assert!(plan(&plus, 0, Some(MAX_MS)).is_err());
        for minutes in [0, 10081, u32::MAX] {
            assert!(plan(&Start { minutes }, 1, None).is_err());
        }
    }

    #[test]
    fn one_windows_request_is_released_by_expiry_or_stop() {
        let mut timer = Timer::default();
        assert!(timer.change(&Indefinite {}).unwrap().active);
        assert!(timer.change(&Extend { minutes: 1 }).is_err());
        assert_eq!(timer.status().remaining_seconds, None);
        timer.change(&Start { minutes: 3 }).unwrap();
        let end = timer.end.unwrap();
        assert!(
            timer
                .change(&Until {
                    time: "99:00".into()
                })
                .is_err()
        );
        assert_eq!(timer.end, Some(end));
        timer.expire(end);
        assert_eq!(timer.status(), Status::default());
        timer.change(&Start { minutes: 1 }).unwrap();
        assert_eq!(timer.change(&Stop {}).unwrap(), Status::default());
    }
}
