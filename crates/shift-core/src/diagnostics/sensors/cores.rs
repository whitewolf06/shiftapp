use windows::{
    Wdk::System::SystemInformation::{
        NtQuerySystemInformation, SystemProcessorPerformanceInformation,
    },
    Win32::System::WindowsProgramming::SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION as Time,
};

#[derive(Default)]
pub(super) struct Cores(Vec<Time>);

impl Cores {
    pub fn sample(&mut self) -> Option<String> {
        let mut next = vec![Time::default(); 256];
        let mut bytes = 0;
        // SAFETY: the typed output buffer is initialized, aligned and valid throughout the call.
        let status = unsafe {
            NtQuerySystemInformation(
                SystemProcessorPerformanceInformation,
                next.as_mut_ptr().cast(),
                size_of_val(next.as_slice()) as u32,
                &mut bytes,
            )
        };
        let count = bytes as usize / size_of::<Time>();
        if status.0 != 0
            || count == 0
            || count > next.len()
            || count * size_of::<Time>() != bytes as usize
        {
            self.0.clear();
            return None;
        }
        next.truncate(count);
        let old = std::mem::replace(&mut self.0, next);
        deltas(&old, &self.0)
    }
}

fn deltas(old: &[Time], new: &[Time]) -> Option<String> {
    if old.len() != new.len() {
        return None;
    }
    old.iter()
        .zip(new)
        .map(|(a, b)| {
            // KernelTime includes the idle thread.
            let total = (b.KernelTime - a.KernelTime) + (b.UserTime - a.UserTime);
            let idle = b.IdleTime - a.IdleTime;
            (total > 0 && idle >= 0).then(|| ((total - idle).max(0) * 100 / total).to_string())
        })
        .collect::<Option<Vec<_>>>()
        .map(|items| items.join("|"))
}

#[test]
fn core_deltas_require_baseline_and_keep_idle_cores() {
    let busy = Time {
        KernelTime: 80,
        UserTime: 20,
        ..Default::default()
    };
    let idle = Time {
        IdleTime: 80,
        KernelTime: 80,
        ..Default::default()
    };
    assert!(deltas(&[], &[busy]).is_none());
    assert_eq!(
        deltas(&[Time::default(); 2], &[busy, idle]).as_deref(),
        Some("100|0")
    );
}
