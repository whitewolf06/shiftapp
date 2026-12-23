//! One query for the logical volume. PDH localizes the English counter names.
//! No WMI subprocesses or synthetic reads/writes. Missing data stays unknown.
use super::pressure::Disk;
use windows::{
    Win32::System::Performance::*,
    core::{HSTRING, PCWSTR},
};

pub(super) struct Query {
    query: PDH_HQUERY,
    counters: [PDH_HCOUNTER; 4],
}

impl Query {
    pub fn open() -> Option<Self> {
        let mut handle = PDH_HQUERY::default();
        // SAFETY: PDH owns the query and all attached counters until Drop.
        unsafe {
            if PdhOpenQueryW(PCWSTR::null(), 0, &mut handle) != 0 {
                return None;
            }
            let mut q = Self {
                query: handle,
                counters: Default::default(),
            };
            let names = [
                "% Idle Time",
                "Avg. Disk sec/Read",
                "Avg. Disk sec/Write",
                "Avg. Disk Queue Length",
            ];
            for (counter, name) in q.counters.iter_mut().zip(names) {
                let path = HSTRING::from(format!(r"\LogicalDisk(C:)\{name}"));
                if PdhAddEnglishCounterW(handle, &path, 0, counter) != 0 {
                    return None;
                }
            }
            // Interval counters need a baseline.
            (PdhCollectQueryData(handle) == 0).then_some(q)
        }
    }

    pub fn read(&self) -> Option<Disk> {
        // SAFETY: query and counters are confined to the sampler thread.
        if unsafe { PdhCollectQueryData(self.query) } != 0 {
            return None;
        }
        let [idle, reads, writes, queue] = self.counters.map(value);
        Some(Disk {
            busy: (100.0 - idle?).clamp(0., 100.).round() as u32,
            read_ms: reads.map(|s| s * 1000.),
            write_ms: writes.map(|s| s * 1000.),
            queue: queue?,
        })
    }
}

fn value(h: PDH_HCOUNTER) -> Option<f64> {
    let mut raw = PDH_FMT_COUNTERVALUE::default();
    // SAFETY: successful PDH_FMT_DOUBLE output selects the doubleValue member.
    unsafe {
        if PdhGetFormattedCounterValue(h, PDH_FMT_DOUBLE, None, &mut raw) != 0
            || !matches!(raw.CStatus, PDH_CSTATUS_VALID_DATA | PDH_CSTATUS_NEW_DATA)
        {
            return None;
        }
        let value = raw.Anonymous.doubleValue;
        (value.is_finite() && value >= 0.).then_some(value)
    }
}

impl Drop for Query {
    fn drop(&mut self) {
        // SAFETY: one close per PdhOpenQueryW success, including partial setup.
        unsafe {
            PdhCloseQuery(self.query);
        }
    }
}
