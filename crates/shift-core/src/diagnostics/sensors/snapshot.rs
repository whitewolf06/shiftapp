//! One read-only NT process snapshot, including the VM whose handle may deny queries.
use windows::{
    Wdk::System::SystemInformation::{NtQuerySystemInformation, SystemProcessInformation},
    Win32::{
        Foundation::{STATUS_BUFFER_TOO_SMALL, STATUS_INFO_LENGTH_MISMATCH, UNICODE_STRING},
        System::WindowsProgramming::SYSTEM_PROCESS_INFORMATION as Header,
    },
};

const MAX_BUFFER: usize = 32 * 1024 * 1024;

#[derive(Default)]
pub(crate) struct Snapshot(Vec<u64>);

pub(crate) struct Process<'a> {
    pub key: (u32, u64),
    pub session: u32,
    pub ticks: u64,
    pub parent: u32,
    pub private: u64,
    pub ws: u64,
    pub name: &'a [u16],
}

impl Snapshot {
    pub(crate) fn read(&mut self) -> Option<Vec<Process<'_>>> {
        if self.0.is_empty() {
            self.0.resize(128 * 1024, 0);
        }
        for _ in 0..4 {
            let capacity = size_of_val(self.0.as_slice());
            let mut length = 0;
            // SAFETY: initialized u64 storage is aligned, writable and retained
            // until the last borrow of the returned process names expires.
            let status = unsafe {
                NtQuerySystemInformation(
                    SystemProcessInformation,
                    self.0.as_mut_ptr().cast(),
                    capacity as u32,
                    &mut length,
                )
            };
            let bytes = length as usize;
            if status == STATUS_INFO_LENGTH_MISMATCH || status == STATUS_BUFFER_TOO_SMALL {
                let needed = bytes.max(capacity + 1).checked_add(256 * 1024)?;
                if needed > MAX_BUFFER {
                    return None;
                }
                self.0.resize(needed.div_ceil(8), 0);
                continue;
            }
            if status.0 != 0 || bytes > capacity {
                return None;
            }
            // SAFETY: bytes fits in the initialized allocation above. Reborrowing
            // through self prevents another query from invalidating the result.
            return parse(unsafe { std::slice::from_raw_parts(self.0.as_ptr().cast(), bytes) });
        }
        None
    }
}

fn image<'a>(record: &'a [u8], name: &UNICODE_STRING) -> Option<&'a [u16]> {
    let length = usize::from(name.Length);
    if length == 0 {
        return Some(&[]);
    }
    if name.Length > name.MaximumLength || !length.is_multiple_of(2) {
        return None;
    }
    let start = (name.Buffer.0 as usize).checked_sub(record.as_ptr() as usize)?;
    let bytes = record.get(start..start.checked_add(length)?)?;
    let ptr = bytes.as_ptr().cast::<u16>();
    if !ptr.is_aligned() {
        return None;
    }
    // SAFETY: only the checked, aligned subrange of this record is borrowed,
    // never the external pointer carried by UNICODE_STRING.
    Some(unsafe { std::slice::from_raw_parts(ptr, length / 2) })
}

fn parse(mut bytes: &[u8]) -> Option<Vec<Process<'_>>> {
    let mut processes = Vec::new();
    loop {
        let prefix = bytes.get(..size_of::<Header>())?;
        // SAFETY: the entire C-layout header is present, contains only integers
        // and raw pointers, and read_unaligned never assumes record alignment.
        let header = unsafe { prefix.as_ptr().cast::<Header>().read_unaligned() };
        let next = header.NextEntryOffset as usize;
        let end = if next == 0 { bytes.len() } else { next };
        if end < prefix.len() {
            return None;
        }
        let record = bytes.get(..end)?;
        let pid = u32::try_from(header.UniqueProcessId.0 as usize).ok()?;
        if pid != 0 {
            // Windows 10/11 NT layout: CreateTime, UserTime and KernelTime
            // occupy bytes 32..56. The public SDK calls the prefix Reserved1.
            let field = |offset: usize| {
                let raw = header.Reserved1.get(offset..offset + 8)?;
                Some(u64::from_le_bytes(raw.try_into().ok()?))
            };
            let created = field(24)?;
            let ticks = field(32)?.checked_add(field(40)?)?;
            processes.push(Process {
                key: (pid, created),
                session: header.SessionId,
                ticks,
                // NT's InheritedFromUniqueProcessId is called Reserved2 by the SDK.
                parent: header.Reserved2 as usize as u32,
                private: header.PrivatePageCount as u64,
                ws: header.WorkingSetSize as u64,
                name: image(record, &header.ImageName)?,
            });
        }
        if next == 0 {
            return Some(processes);
        }
        bytes = bytes.get(next..)?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn malformed_records_cannot_escape_the_snapshot() {
        let mut data = vec![0u8; size_of::<Header>()];
        assert!(parse(&data[1..]).is_none());
        data[0] = 4;
        assert!(parse(&data).is_none());
        data[..4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(parse(&data).is_none());
        let name = UNICODE_STRING {
            Length: 6,
            MaximumLength: 6,
            ..Default::default()
        };
        assert!(image(&data, &name).is_none());
    }

    #[test]
    fn own_process_has_the_same_creation_as_win32() {
        use windows::Win32::{
            Foundation::FILETIME,
            System::Threading::{GetCurrentProcess, GetProcessTimes},
        };
        let mut snapshot = Snapshot::default();
        let processes = snapshot.read().unwrap();
        let this = processes
            .iter()
            .find(|p| p.key.0 == std::process::id())
            .unwrap();
        let mut times = [FILETIME::default(); 4];
        let [creation, exit, kernel, user] = &mut times;
        // SAFETY: the current-process pseudo-handle is valid for the entire test,
        // and the four output values are writable and disjoint.
        unsafe { GetProcessTimes(GetCurrentProcess(), creation, exit, kernel, user) }.unwrap();
        let ticks = |t: &FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
        assert_eq!(this.key.1, ticks(creation));
        assert!(this.ticks <= ticks(kernel) + ticks(user));
        assert!(this.ws > 0);
    }
}
