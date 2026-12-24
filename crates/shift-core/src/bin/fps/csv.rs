//! PresentMon v2 metrics with --qpc_time. Never count a Present without display data.
use shift_core::frame_bus::Bus;
use std::io::BufRead;

struct Columns {
    len: usize,
    pid: usize,
    chain: usize,
    cpu: usize,
    latency: usize,
    displayed: usize,
}
impl Columns {
    fn header(line: &str) -> Option<Self> {
        let cols: Vec<_> = line.split(',').collect();
        let find = |key: &str| cols.iter().position(|s| *s == key);
        Some(Self {
            len: cols.len(),
            pid: find("ProcessID")?,
            chain: find("SwapChainAddress")?,
            cpu: find("CPUStartQPC")?,
            latency: find("DisplayLatency")?,
            displayed: find("DisplayedTime")?,
        })
    }
    fn frame(&self, line: &str, hz: u64) -> Option<(u64, u32, u32, u64)> {
        // PresentMon emits the executable name without escaping commas. Do not
        // accept shifted columns or use any text from that name.
        let fields: Vec<_> = line.split(',').collect();
        if fields.len() != self.len {
            return None;
        }
        let pid = fields[self.pid].parse::<u32>().ok()?;
        let qpc = fields[self.cpu].parse::<u64>().ok()?;
        let latency = fields[self.latency].parse::<f64>().ok()?;
        let duration = fields[self.displayed].parse::<f64>().ok()?;
        if pid == 0
            || qpc == 0
            || !(0.0..=86_400_000.).contains(&latency)
            || !(0.001..=86_400_000.).contains(&duration)
        {
            return None;
        }
        let chain = fields[self.chain].strip_prefix("0x")?;
        let address = u64::from_str_radix(chain, 16).ok()?;
        let id = address
            .to_le_bytes()
            .iter()
            .fold(2166136261u32, |x, b| (x ^ *b as u32).wrapping_mul(16777619));
        let end = qpc.checked_add(((latency + duration) * hz as f64 / 1000.).round() as u64)?;
        Some((end, pid, id, (duration * 1000.).round() as u64))
    }
}

pub fn read(mut input: impl BufRead, bus: &Bus, hz: u64) -> bool {
    let mut buf = Vec::with_capacity(512);
    let mut header = None;
    loop {
        buf.clear();
        match input.read_until(b'\n', &mut buf) {
            Ok(0) => return true,
            Err(_) => return false,
            _ => {}
        }
        let line = String::from_utf8_lossy(&buf);
        let line = line.trim_end().trim_start_matches('\u{feff}');
        if line.starts_with("Application,") {
            header = Columns::header(line);
            if header.is_none() {
                return false;
            }
        } else if let Some((time, pid, chain, us)) = header.as_ref().and_then(|h| h.frame(line, hz))
        {
            bus.publish(time, pid, chain, us)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shift_core::frame_bus::{Mapping, ticks};
    #[test]
    #[ignore = "requires a replay of PresentMon 2.6.1 Tests/Gold/test_case_2.etl"]
    fn intel_gold_replay() {
        let file = std::fs::File::open(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../target/pm-probe.csv"
        ))
        .unwrap();
        let view = Mapping::new(ticks(), true).unwrap();
        assert!(read(std::io::BufReader::new(file), view.bus(), 10_000_000));
        let mut shown = vec![];
        assert!(
            view.bus()
                .drain(&mut 0, |t, p, _, us| shown.push((t, p, us)))
        );
        assert_eq!(shown[0], (8087027348, 1300, 33378));
        assert_eq!(shown.len(), 91);
        assert_eq!(shown.iter().map(|r| r.2).sum::<u64>(), 2136236);
        assert_eq!(shown.iter().map(|r| r.2).max(), Some(400331));
    }

    #[test]
    fn uses_display_duration_not_submission_spacing() {
        let view = Mapping::new(ticks(), true).unwrap();
        let data = "Application,ProcessID,SwapChainAddress,CPUStartQPC,DisplayLatency,DisplayedTime\r\n\
        racer.exe,7,0xC,100000,2,22.125\n\
        racer.exe,7,0xC,100500,NA,NA\n\
        racer.exe,7,0xC,100800,0,0\n\
        racer.exe,7,0xC,101000,3,NaN\n\
        racer.exe,7,0xC,122125,2,502.5\n";
        assert!(read(data.as_bytes(), view.bus(), 1_000_000));
        let mut seen = vec![];
        assert!(
            view.bus()
                .drain(&mut 0, |t, p, _, us| seen.push((t, p, us)))
        );
        assert_eq!(seen, [(124125, 7, 22125), (626625, 7, 502500)]);
        assert!(!read(
            "Application,ProcessID,FrameTime\n".as_bytes(),
            view.bus(),
            1
        ));
    }
}
