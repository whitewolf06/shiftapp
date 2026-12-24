//! On-demand, system-wide counters. A fresh popup starts with a new CPU baseline.
use windows::Win32::{
    Foundation::FILETIME,
    System::{
        SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
        Threading::GetSystemTimes,
    },
};

#[derive(Default)]
pub(crate) struct Meters {
    free: Option<u64>,
    total: Option<u64>,
    previous: Option<Times>,
}

#[derive(Clone, Copy)]
struct Times {
    idle: u64,
    kernel: u64,
    user: u64,
}

impl Meters {
    pub(crate) fn available_mib(&self) -> Option<u64> {
        self.free.map(|n| n / 1_048_576)
    }

    pub(crate) fn total_ram(&self) -> Option<u64> {
        self.total
    }

    pub(crate) fn sample(&mut self) -> (Option<u32>, Option<u32>) {
        let cpu = self.update(times());
        let mut memory = MEMORYSTATUSEX {
            dwLength: size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        // SAFETY: the size matches the initialized writable buffer for the synchronous call.
        let ram = unsafe { GlobalMemoryStatusEx(&mut memory) }
            .ok()
            .and_then(|()| used(memory.ullTotalPhys, memory.ullAvailPhys));
        self.total = ram.map(|_| memory.ullTotalPhys);
        self.free = ram.map(|_| memory.ullAvailPhys);
        (cpu, ram)
    }

    fn update(&mut self, next: Option<Times>) -> Option<u32> {
        let before = std::mem::replace(&mut self.previous, next)?;
        let now = next?;
        // GetSystemTimes includes idle in kernel time. Use deltas across all CPUs.
        let kernel = now.kernel.checked_sub(before.kernel)?;
        let user = now.user.checked_sub(before.user)?;
        let idle = now.idle.checked_sub(before.idle)?;
        used(kernel.checked_add(user)?, idle)
    }
}

fn used(total: u64, available: u64) -> Option<u32> {
    if total == 0 {
        return None;
    }
    let busy = u128::from(total.saturating_sub(available));
    let total = u128::from(total);
    Some(((busy * 100 + total / 2) / total) as u32)
}

fn times() -> Option<Times> {
    let mut idle = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    // SAFETY: all three distinct FILETIME outputs stay valid for the whole call.
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.ok()?;
    let ticks = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
    Some(Times {
        idle: ticks(idle),
        kernel: ticks(kernel),
        user: ticks(user),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentage_rounds_and_clamps_without_overflow() {
        assert_eq!(used(0, 0), None);
        assert_eq!(used(4, 8), Some(0));
        assert_eq!(used(5, 5), Some(0));
        assert_eq!(used(3, 1), Some(67));
        assert_eq!(used(200, 199), Some(1));
        assert_eq!(used(u64::MAX, 0), Some(100));
    }

    #[test]
    fn cpu_needs_two_valid_samples_and_counts_idle_once() {
        let mut meters = Meters::default();
        let start = Times {
            idle: 1,
            kernel: 3,
            user: 2,
        };
        let later = Times {
            idle: 7,
            kernel: 11,
            user: 4,
        };
        assert_eq!(meters.update(Some(start)), None);
        assert_eq!(meters.update(Some(later)), Some(40));
        assert_eq!(meters.update(Some(later)), None);
        assert_eq!(meters.update(Some(start)), None);
        assert_eq!(meters.update(None), None);
        assert_eq!(meters.update(Some(start)), None);
        assert_eq!(meters.update(Some(later)), Some(40));
    }
}
