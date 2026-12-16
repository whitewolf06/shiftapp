//! Read an existing Core Temp export. No hardware access or sensor service startup.
use windows::{
    Win32::{
        Foundation::CloseHandle,
        System::Memory::{FILE_MAP_READ, MapViewOfFile, OpenFileMappingW, UnmapViewOfFile},
    },
    core::w,
};

// Core Temp SDK CORE_TEMP_SHARED_DATA. Read only the fixed prefix through both
// one-byte flags, independent of struct padding and newer extended fields.
const TJ_MAX: usize = 256 * 4;
const CORES: usize = TJ_MAX + 128 * 4;
const SOCKETS: usize = CORES + 4;
const TEMPS: usize = SOCKETS + 4;
const FAHRENHEIT: usize = TEMPS + 256 * 4 + 4 * 4 + 100;
const DELTA: usize = FAHRENHEIT + 1;
type Snapshot = [u8; DELTA + 1];

pub(super) fn cpu_temp_c() -> Option<f32> {
    // SAFETY: the name is a static UTF-16 string. The view retains its own mapping
    // reference after closing the handle. Its requested extent covers both copies.
    let (a, b) = unsafe {
        let handle = OpenFileMappingW(FILE_MAP_READ.0, false, w!("CoreTempMappingObject")).ok()?;
        let view = MapViewOfFile(handle, FILE_MAP_READ, 0, 0, size_of::<Snapshot>());
        let _ = CloseHandle(handle);
        let ptr = view.Value.cast::<Snapshot>();
        if ptr.is_null() {
            return None;
        }
        // An external writer may update this view. Avoid shared Rust references
        // and any typed access to untrusted bytes. Every byte pattern is valid.
        let copies = (ptr.read_volatile(), ptr.read_volatile());
        let _ = UnmapViewOfFile(view);
        copies
    };
    if a[TJ_MAX..] != b[TJ_MAX..] {
        return None;
    }
    hottest(&a)
}

fn hottest(data: &Snapshot) -> Option<f32> {
    let word = |at: usize| Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?));
    let cores = word(CORES)? as usize;
    let sockets = word(SOCKETS)? as usize;
    if !(1..=128).contains(&sockets) || !(1..=256 / sockets).contains(&cores) {
        return None;
    }

    let mut peak = 0f32;
    for index in 0..cores * sockets {
        let value = f32::from_bits(word(TEMPS + 4 * index)?);
        let celsius = match (data[FAHRENHEIT], data[DELTA]) {
            (0, 0) => value,
            (1, 0) => (value - 32.0) / 1.8,
            (0, 1) if value >= 0.0 => {
                let limit = word(TJ_MAX + 4 * (index / cores))?;
                if !(40..=150).contains(&limit) {
                    return None;
                }
                limit as f32 - value
            }
            // No reliable unit for TjMax in combined Fahrenheit + delta mode.
            _ => return None,
        };
        if !(1.0..=150.0).contains(&celsius) {
            return None;
        }
        peak = peak.max(celsius);
    }
    Some(peak)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(data: &mut Snapshot, at: usize, value: u32) {
        data[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }

    fn pair(a: f32, b: f32) -> Snapshot {
        let mut data = [0; 2686];
        write(&mut data, CORES, 2);
        write(&mut data, SOCKETS, 1);
        write(&mut data, TEMPS, a.to_bits());
        write(&mut data, TEMPS + 4, b.to_bits());
        data
    }

    #[test]
    fn returns_hottest_core_in_celsius() {
        assert_eq!(hottest(&pair(46.0, 56.5)), Some(56.5));
        let mut data = pair(122.0, 104.0);
        data[FAHRENHEIT] = 1;
        assert!((hottest(&data).unwrap() - 50.0).abs() < 0.001);
    }

    #[test]
    fn uses_per_socket_limits_for_delta() {
        let mut data = pair(20.0, 17.0);
        write(&mut data, CORES, 1);
        write(&mut data, SOCKETS, 2);
        write(&mut data, TJ_MAX, 100);
        write(&mut data, TJ_MAX + 4, 90);
        data[DELTA] = 1;
        assert_eq!(hottest(&data), Some(80.0));
        data[FAHRENHEIT] = 1;
        assert_eq!(hottest(&data), None);
    }

    #[test]
    fn rejects_inconsistent_or_unavailable_sensors() {
        for bad in [0.0, f32::NAN, f32::INFINITY, 999.0] {
            assert_eq!(hottest(&pair(52.0, bad)), None);
        }
        for (cores, sockets) in [(0, 1), (1, 0), (2, 129), (257, 1), (u32::MAX, 128)] {
            let mut data = pair(44.0, 49.0);
            write(&mut data, CORES, cores);
            write(&mut data, SOCKETS, sockets);
            assert_eq!(hottest(&data), None);
        }
    }
}
