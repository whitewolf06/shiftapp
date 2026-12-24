use windows::Win32::{
    Foundation::{FILETIME, SYSTEMTIME},
    System::{
        SystemInformation::GetSystemTimeAsFileTime,
        Time::{
            FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime,
            TzSpecificLocalTimeToSystemTime,
        },
    },
};

fn ticks(t: FILETIME) -> u64 {
    (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)
}

fn calendar(t: u64) -> windows::core::Result<SYSTEMTIME> {
    let mut out = SYSTEMTIME::default();
    let file = FILETIME {
        dwHighDateTime: (t >> 32) as u32,
        dwLowDateTime: t as u32,
    };
    // SAFETY: inputs and output are distinct stack values.
    unsafe { FileTimeToSystemTime(&file, &mut out)? };
    Ok(out)
}

fn local(t: u64) -> windows::core::Result<SYSTEMTIME> {
    let mut out = SYSTEMTIME::default();
    // SAFETY: None selects the current Windows time zone.
    unsafe { SystemTimeToTzSpecificLocalTime(None, &calendar(t)?, &mut out)? };
    Ok(out)
}

pub(crate) fn hours(time: &str) -> Option<(u16, u16)> {
    let [a, b, b':', c, d] = *time.as_bytes() else {
        return None;
    };
    if ![a, b, c, d].iter().all(u8::is_ascii_digit) {
        return None;
    }
    let pair = |a: u8, b: u8| u16::from((a - b'0') * 10 + b - b'0');
    let (h, m) = (pair(a, b), pair(c, d));
    (h < 24 && m < 60).then_some((h, m))
}

pub fn until(time: &str) -> Option<u64> {
    let (h, m) = hours(time)?;
    // SAFETY: no parameters or borrowed memory.
    let now = ticks(unsafe { GetSystemTimeAsFileTime() });
    let mut target = local(now).ok()?;
    let tomorrow = (h, m) <= (target.wHour, target.wMinute);
    target.wHour = h;
    target.wMinute = m;
    target.wSecond = 0;
    target.wMilliseconds = 0;
    let mut file = FILETIME::default();
    let mut utc = SYSTEMTIME::default();
    // SAFETY: move one calendar day in local time before converting to UTC.
    unsafe {
        if tomorrow {
            SystemTimeToFileTime(&target, &mut file).ok()?;
            target = calendar(ticks(file) + 864_000_000_000).ok()?;
        }
        TzSpecificLocalTimeToSystemTime(None, &target, &mut utc).ok()?;
        SystemTimeToFileTime(&utc, &mut file).ok()?;
    }
    let check = local(ticks(file)).ok()?;
    // A missing local hour on a daylight-saving transition is not a valid choice.
    if (check.wDay, check.wHour, check.wMinute) != (target.wDay, h, m) {
        return None;
    }
    ticks(file)
        .checked_sub(now)
        .map(|t| t.div_ceil(10_000))
        .filter(|&v| v > 0)
}

pub fn end(ms: u64) -> Option<String> {
    // SAFETY: no parameters or borrowed memory.
    let now = ticks(unsafe { GetSystemTimeAsFileTime() });
    // The wall clock and the uptime tick can differ by a clock quantum.
    // A requested 21:30:00 must not flicker between 21:29 and 21:30.
    let t = local(now + (ms + 32) * 10_000).ok()?;
    Some(format!("{:02}:{:02}", t.wHour, t.wMinute))
}

#[test]
fn local_time_is_strict_and_wraps_at_midnight() {
    for bad in [
        "", "9:00", "00:60", "24:00", "ab:cd", "10:00x", "+1:50", "99:99",
    ] {
        assert!(hours(bad).is_none());
    }
    assert_eq!(hours("23:59"), Some((23, 59)));
    let next = until(&end(0).unwrap()).unwrap();
    assert!((22 * 3_600_000..=25 * 3_600_000).contains(&next));
}
