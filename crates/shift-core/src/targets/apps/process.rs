//! Keep the same process handle from identity checks through the last readback.
use super::{Key, Mode, identity, metrics};
use serde::{Deserialize, Serialize};
use std::{
    mem::size_of,
    path::PathBuf,
    ptr::{from_mut, from_ref},
};
use windows::{
    Win32::{
        Foundation::HANDLE,
        System::Threading::{
            ABOVE_NORMAL_PRIORITY_CLASS, BELOW_NORMAL_PRIORITY_CLASS, GetPriorityClass,
            GetProcessInformation, NORMAL_PRIORITY_CLASS, OpenProcess, PROCESS_CREATION_FLAGS,
            PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            PROCESS_POWER_THROTTLING_EXECUTION_SPEED as SPEED, PROCESS_POWER_THROTTLING_STATE,
            PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_INFORMATION, PROCESS_SYNCHRONIZE,
            ProcessPowerThrottling, SetPriorityClass, SetProcessInformation,
        },
    },
    core::Owned,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Original {
    Normal,
    AboveNormal,
    System,
    FullSpeed,
}
impl Original {
    pub fn mode(self) -> Mode {
        match self {
            Self::Normal | Self::AboveNormal => Mode::Low,
            _ => Mode::Eco,
        }
    }
}

pub struct Handle {
    pub path: PathBuf,
    process: Owned<HANDLE>,
}

pub enum ApplyError {
    Unchanged(&'static str),
    Unconfirmed,
}
fn power(handle: &Owned<HANDLE>) -> Option<PROCESS_POWER_THROTTLING_STATE> {
    let mut state = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ..Default::default()
    };
    // SAFETY: exact PROCESS_POWER_THROTTLING_STATE buffer on a verified query handle.
    unsafe {
        GetProcessInformation(
            **handle,
            ProcessPowerThrottling,
            from_mut(&mut state).cast(),
            size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        )
    }
    .ok()?;
    Some(state)
}
pub(crate) fn eco_active(handle: &Owned<HANDLE>) -> Option<bool> {
    let state = power(handle)?;
    Some(state.ControlMask & state.StateMask & SPEED != 0)
}

impl Handle {
    pub(super) fn open(
        (pid, created): Key,
        write: bool,
        owner: &identity::Owner,
        path: &mut [u16],
    ) -> Option<Self> {
        let mut flags = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE;
        if write {
            flags |= PROCESS_SET_INFORMATION;
        }
        // SAFETY: successful non-inheritable open transfers one owned handle.
        let process = unsafe { Owned::new(OpenProcess(flags, false, pid).ok()?) };
        let n = identity::inspect(&process, owner, path)?;
        let image = String::from_utf16(path.get(..n)?).ok()?;
        if metrics::Sample::read(&process)?.creation != created {
            return None;
        }
        Some(Self {
            process,
            path: PathBuf::from(image),
        })
    }
    pub(super) fn sample(&self) -> Option<metrics::Sample> {
        if !identity::alive(&self.process) {
            return None;
        }
        metrics::Sample::read(&self.process)
    }
    pub(super) fn ram(&self) -> u64 {
        metrics::memory(&self.process).0.unwrap_or_default()
    }
    pub(super) fn eco_supported(&self) -> bool {
        power(&self.process).is_some()
    }
    fn priority(&self) -> PROCESS_CREATION_FLAGS {
        // SAFETY: the live handle has PROCESS_QUERY_LIMITED_INFORMATION.
        PROCESS_CREATION_FLAGS(unsafe { GetPriorityClass(*self.process) })
    }

    pub fn original(&self, mode: Mode) -> Result<Option<Original>, &'static str> {
        match mode {
            Mode::Low => match self.priority() {
                NORMAL_PRIORITY_CLASS => Ok(Some(Original::Normal)),
                ABOVE_NORMAL_PRIORITY_CLASS => Ok(Some(Original::AboveNormal)),
                BELOW_NORMAL_PRIORITY_CLASS => Ok(None),
                _ => Err("Особый приоритет оставлен без изменений"),
            },
            Mode::Eco => {
                let state = power(&self.process).ok_or("EcoQoS недоступен для этого процесса")?;
                Ok(if state.ControlMask & SPEED == 0 {
                    Some(Original::System)
                } else if state.StateMask & SPEED == 0 {
                    Some(Original::FullSpeed)
                } else {
                    None
                })
            }
        }
    }

    pub fn applied(&self, mode: Mode) -> Option<bool> {
        match mode {
            Mode::Eco => eco_active(&self.process),
            Mode::Low => {
                let priority = self.priority();
                (priority.0 != 0).then_some(priority == BELOW_NORMAL_PRIORITY_CLASS)
            }
        }
    }

    // Touch only execution speed. Preserve timer resolution and all unrelated bits.
    fn set(&self, original: Original, restore: bool) -> Result<(), &'static str> {
        match original.mode() {
            Mode::Low => {
                let value = if !restore {
                    BELOW_NORMAL_PRIORITY_CLASS
                } else if original == Original::Normal {
                    NORMAL_PRIORITY_CLASS
                } else {
                    ABOVE_NORMAL_PRIORITY_CLASS
                };
                // SAFETY: verified same-session process and a fixed documented priority.
                unsafe { SetPriorityClass(*self.process, value) }
                    .map_err(|_| "Windows не разрешила изменить приоритет")?;
            }
            Mode::Eco => {
                let mut state =
                    power(&self.process).ok_or("Не удалось прочитать состояние EcoQoS")?;
                if restore && original == Original::System {
                    state.ControlMask &= !SPEED;
                } else {
                    state.ControlMask |= SPEED;
                }
                if restore {
                    state.StateMask &= !SPEED;
                } else {
                    state.StateMask |= SPEED;
                }
                state.StateMask &= state.ControlMask;
                // SAFETY: the original, locally queried structure lives through the call.
                unsafe {
                    SetProcessInformation(
                        *self.process,
                        ProcessPowerThrottling,
                        from_ref(&state).cast(),
                        size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
                    )
                }
                .map_err(|_| "Windows не разрешила изменить EcoQoS")?;
            }
        }
        Ok(())
    }

    pub fn apply(&self, original: Original) -> Result<(), ApplyError> {
        use ApplyError::*;
        if self.original(original.mode()).map_err(Unchanged)? != Some(original) {
            return Err(Unchanged("Настройка уже изменилась"));
        }
        self.set(original, false).map_err(Unchanged)?;
        if self.applied(original.mode()) != Some(true) {
            return Err(Unconfirmed);
        }
        Ok(())
    }
    pub fn restore(&self, original: Original) -> Result<&'static str, &'static str> {
        match self.applied(original.mode()) {
            Some(false) => return Ok("Сохранили текущее значение"),
            None => return Err("Не удалось проверить текущее значение"),
            Some(true) => {}
        }
        self.set(original, true)?;
        if self.original(original.mode())? != Some(original) {
            return Err("Не удалось подтвердить возврат");
        }
        Ok("Исходная настройка восстановлена")
    }
}
