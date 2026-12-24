//! Derive the same incident index from the live stream and from older CSVs.
//! Thresholds describe resource use. They cannot prove that a game stalled.
use std::collections::VecDeque;

#[derive(serde::Serialize)]
pub(super) struct Incident {
    pub at: usize,
    utc: String,
    kind: &'static str,
    value: Option<f64>,
}

#[derive(Default)]
pub(super) struct Index {
    events: VecDeque<Incident>,
    peaks: [Option<Incident>; 5],
    pub marks: VecDeque<usize>,
    elapsed: Option<u64>,
    game: Option<bool>,
    growth: bool,
    cpu: Option<f64>,
}

impl Index {
    fn push(&mut self, event: Incident) {
        if self.events.len() == 1024 {
            self.events.pop_front();
        }
        self.events.push_back(event);
    }

    pub fn events(&self, first: usize) -> Vec<&Incident> {
        let mut events: Vec<_> = self
            .events
            .iter()
            .chain(self.peaks.iter().flatten())
            .filter(|e| e.at >= first)
            .collect();
        events.sort_by_key(|event| event.at);
        events
    }

    pub fn observe<'a>(&mut self, at: usize, cell: impl Fn(&str) -> Option<&'a str>) {
        let utc = cell("shiftapp_utc").unwrap_or_default();
        let event = |kind, value| Incident {
            at,
            utc: utc.to_owned(),
            kind,
            value,
        };
        if cell("mark") == Some("1") {
            if self.marks.len() == 1024 {
                self.marks.pop_front();
            }
            self.marks.push_back(at);
            self.push(event("mark", None));
        }

        let ms = cell("elapsed_ms").and_then(|s| s.parse::<u64>().ok());
        let gap = ms
            .zip(self.elapsed)
            .and_then(|(end, start)| end.checked_sub(start))
            .filter(|&len| len > 2500);
        self.elapsed = ms;
        if let Some(length) = gap {
            self.push(event("gap", Some(length as f64 / 1000.0)));
        }

        let game = cell("game") == Some("1");
        let switched = self.game.replace(game).is_some_and(|old| old != game);
        if switched {
            self.push(event(if game { "game" } else { "work" }, None));
        }
        let growth = cell("growth").is_some_and(|v| !v.is_empty());
        if growth && !self.growth {
            self.push(event("growth", None));
        }
        self.growth = growth;

        let number = |k| {
            cell(k)
                .and_then(|s| s.parse::<f64>().ok())
                .filter(|n| n.is_finite() && *n >= 0.0)
        };
        let cpu = number("cpu_pct");
        if let Some(ms) = number("frame_peak_ms").filter(|v| *v >= 50.) {
            self.push(event("frame", Some(ms)));
        }
        let ram = number("ram_available_mib")
            .zip(number("ram_total_mib"))
            .filter(|(free, all)| *all > 0.0 && free <= all)
            .map(|(free, all)| 100.0 * (all - free) / all);
        let reset = gap.is_some() || switched;
        let jumped = !reset
            && cpu
                .zip(self.cpu)
                .is_some_and(|(n, last)| n >= 70.0 && n - last >= 35.0);
        self.cpu = cpu;
        let latency = number("disk_c_read_ms")
            .into_iter()
            .chain(number("disk_c_write_ms"))
            .reduce(f64::max);
        for (i, (kind, reading, threshold)) in [
            ("cpu", cpu, 90.0),
            ("gpu", number("gpu_pct"), 95.0),
            ("ram", ram, 90.0),
            ("disk", number("disk_c_busy_pct"), 95.0),
            ("disk_latency", latency, 50.0),
        ]
        .into_iter()
        .enumerate()
        {
            let current = reading.filter(|&v| kind == "disk_latency" || v <= 100.0);
            if (reset || current.is_none_or(|v| v < threshold - 5.0))
                && let Some(peak) = self.peaks[i].take()
            {
                self.push(peak);
            }
            if let Some(value) = current
                && (value >= threshold || (i == 0 && jumped))
                && self.peaks[i]
                    .as_ref()
                    .and_then(|e| e.value)
                    .is_none_or(|last| value > last)
            {
                self.peaks[i] = Some(event(kind, Some(value)));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn disk_peaks_coalesce_until_a_gap_and_delay_can_come_from_either_direction() {
        let mut index = super::Index::default();
        for (i, (busy, read, write)) in [
            ("95", "50", ""),
            ("100", "26", "117"),
            ("100", "26", "117"),
            ("", "", ""),
            ("96", "0", "51"),
            ("101", "NaN", "-1"),
        ]
        .into_iter()
        .enumerate()
        {
            index.observe(i, |key| match key {
                "disk_c_busy_pct" => Some(busy),
                "disk_c_read_ms" => Some(read),
                "disk_c_write_ms" => Some(write),
                _ => None,
            });
        }
        let peaks: Vec<_> = index
            .events(0)
            .into_iter()
            .map(|e| (e.at, e.kind, e.value.unwrap()))
            .collect();
        assert_eq!(
            peaks,
            [
                (1, "disk", 100.),
                (1, "disk_latency", 117.),
                (4, "disk", 96.),
                (4, "disk_latency", 51.)
            ]
        );
    }

    use super::*;

    #[test]
    fn sustained_load_has_one_peak_until_recovery_or_mode_change() {
        let mut index = Index::default();
        for (i, cpu) in ["10", "72", "20", "92", "88", "98", "100", "87", "80", "90"]
            .iter()
            .enumerate()
        {
            index.observe(i, |k| match k {
                "cpu_pct" => Some(*cpu),
                "game" if i >= 6 => Some("1"),
                "growth" if i >= 7 => Some("warning"),
                _ => None,
            });
        }
        let events = index
            .events(0)
            .into_iter()
            .map(|e| (e.at, e.kind))
            .collect::<Vec<_>>();
        assert_eq!(
            events,
            [
                (1, "cpu"),
                (5, "cpu"),
                (6, "game"),
                (6, "cpu"),
                (7, "growth"),
                (9, "cpu")
            ]
        );
    }

    #[test]
    fn gaps_use_monotonic_time_and_events_are_bounded() {
        let mut index = Index::default();
        for i in 0..1050 {
            let ms = (3000 * i).to_string();
            index.observe(i, |key| match key {
                "elapsed_ms" => Some(ms.as_str()),
                "mark" => Some("1"),
                "gpu_pct" => Some("101"),
                "ram_total_mib" | "ram_available_mib" => Some("0"),
                _ => None,
            });
        }
        assert_eq!(index.marks.len(), 1024);
        assert_eq!(index.events(0).len(), 1024);
        let recent = index.events(1049);
        assert_eq!(recent.len(), 2);
        assert_eq!(recent[1].kind, "gap");
        assert_eq!(recent[1].value, Some(3.0));
    }
}
