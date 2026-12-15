//! Process CPU is a fraction of all active logical processors, not of one thread.
use std::{mem::size_of, ptr::from_mut, time::Instant};
use windows::{
    Win32::{
        Foundation::{FILETIME, HANDLE},
        System::{
            ProcessStatus::{
                GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
            },
            Threading::{
                ABOVE_NORMAL_PRIORITY_CLASS, ALL_PROCESSOR_GROUPS, BELOW_NORMAL_PRIORITY_CLASS,
                GetActiveProcessorCount, GetPriorityClass, GetProcessTimes, NORMAL_PRIORITY_CLASS,
                PROCESS_CREATION_FLAGS,
            },
        },
    },
    core::Owned,
};

pub(super) fn processors() -> u32 {
    // SAFETY: ALL_PROCESSOR_GROUPS is the documented aggregate group selector.
    unsafe { GetActiveProcessorCount(ALL_PROCESSOR_GROUPS) }
}

fn classify(priority: PROCESS_CREATION_FLAGS) -> Option<bool> {
    match priority {
        NORMAL_PRIORITY_CLASS | ABOVE_NORMAL_PRIORITY_CLASS => Some(true),
        BELOW_NORMAL_PRIORITY_CLASS => Some(false),
        _ => None,
    }
}

pub(super) fn eligible(process: &Owned<HANDLE>) -> Option<bool> {
    // SAFETY: the owned process handle has query access for this call.
    classify(PROCESS_CREATION_FLAGS(unsafe {
        GetPriorityClass(**process)
    }))
}

fn ticks(time: FILETIME) -> u64 {
    (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
}

pub(super) struct Sample {
    pub creation: u64,
    time: Instant,
    cpu_ticks: u64,
}

impl Sample {
    pub fn read(process: &Owned<HANDLE>) -> Option<Self> {
        let mut created = FILETIME::default();
        let mut exited = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        // SAFETY: handle is retained and each output is an independent, writable FILETIME.
        unsafe {
            GetProcessTimes(**process, &mut created, &mut exited, &mut kernel, &mut user).ok()?;
        }
        Some(Self {
            creation: ticks(created),
            time: Instant::now(),
            cpu_ticks: ticks(kernel).checked_add(ticks(user))?,
        })
    }

    pub fn percent(&self, end: &Self, processors: u32) -> Option<f64> {
        let elapsed = end.time.checked_duration_since(self.time)?;
        if processors == 0 || elapsed.is_zero() || self.creation != end.creation {
            return None;
        }
        let used = end.cpu_ticks.checked_sub(self.cpu_ticks)? as f64 / 10_000_000.0;
        let capacity = elapsed.as_secs_f64() * f64::from(processors);
        // Thread accounting is quantized, particularly on very short intervals.
        Some((100.0 * used / capacity).min(100.0))
    }
}

pub(super) fn memory(process: &Owned<HANDLE>) -> (Option<u64>, Option<u64>) {
    let size = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
    let mut memory = PROCESS_MEMORY_COUNTERS_EX {
        cb: size,
        ..Default::default()
    };
    // SAFETY: PSAPI accepts the extended structure through its common C-layout prefix.
    // Both cb and the writable buffer size describe the complete EX structure.
    let ptr = from_mut(&mut memory).cast::<PROCESS_MEMORY_COUNTERS>();
    if unsafe { GetProcessMemoryInfo(**process, ptr, size) }.is_err() {
        return (None, None);
    }
    (
        Some(memory.WorkingSetSize as u64),
        Some(memory.PrivateUsage as u64),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use windows::Win32::System::Threading::{HIGH_PRIORITY_CLASS, IDLE_PRIORITY_CLASS};

    #[test]
    fn one_busy_thread_on_sixteen_cpus_counts_as_six_and_a_quarter_percent() {
        let start = Sample {
            creation: 12,
            time: Instant::now(),
            cpu_ticks: 700,
        };
        let mut end = Sample {
            creation: start.creation,
            time: start.time + Duration::from_millis(350),
            cpu_ticks: start.cpu_ticks + 3_500_000,
        };
        let value = start.percent(&end, 16).unwrap();
        assert!((value - 6.25).abs() < 1e-10);
        assert_eq!(start.percent(&end, 0), None);
        assert_eq!(start.percent(&start, 16), None);
        end.cpu_ticks = start.cpu_ticks;
        assert_eq!(start.percent(&end, 16), Some(0.0));
        end.cpu_ticks -= 1;
        assert_eq!(start.percent(&end, 16), None);
        end.cpu_ticks = u64::MAX;
        assert_eq!(start.percent(&end, 16), Some(100.0));
        end.creation += 1;
        assert_eq!(start.percent(&end, 16), None);
    }

    #[test]
    fn below_normal_is_observable_but_never_selectable() {
        assert_eq!(classify(NORMAL_PRIORITY_CLASS), Some(true));
        assert_eq!(classify(ABOVE_NORMAL_PRIORITY_CLASS), Some(true));
        assert_eq!(classify(BELOW_NORMAL_PRIORITY_CLASS), Some(false));
        assert_eq!(classify(HIGH_PRIORITY_CLASS), None);
        assert_eq!(classify(IDLE_PRIORITY_CLASS), None);
        assert_eq!(classify(PROCESS_CREATION_FLAGS(0)), None);
    }
}
