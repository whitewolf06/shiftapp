//! Read only ShiftApp CSVs in the configured directory. Keep each response bounded.
use super::{incidents::Index, storage};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::{
    fs,
    io::{self, Read},
    path::Path,
};

const WINDOW: usize = 361;
const MAX_BYTES: usize = 2 << 20;
const FIELDS: &[&str] = &[
    "shiftapp_utc",
    "elapsed_ms",
    "foreground_exe",
    "foreground_pid",
    "foreground_creation",
    "frame_state",
    "fps",
    "frame_peak_ms",
    "frame_us",
    "frame_ago_ms",
    "docker",
    "docker_elapsed_ms",
    "game",
    "mark",
    "cpu_pct",
    "gpu_pct",
    "disk_c_busy_pct",
    "disk_c_queue",
    "disk_c_read_ms",
    "disk_c_write_ms",
    "disk_c_age_ms",
    "group_cpu_pct",
    "group_alive",
    "group_ws_mib",
    "ram_available_mib",
    "ram_total_mib",
    "vram_used_mib",
    "vram_total_mib",
    "cpu_temp_c",
    "gpu_temp_c",
    "wsl_cpu_pct",
    "node_cpu_pct",
    "cores",
    "top_cpu",
    "outside",
    "outside_docker",
    "branches",
    "growth",
];

pub(super) fn read(
    dir: &Path,
    file: Option<&str>,
    at: Option<usize>,
    wide: bool,
) -> io::Result<Value> {
    let mut files = Vec::new();
    if dir.try_exists()? {
        storage::check_dir(dir)?;
        for entry in fs::read_dir(dir)? {
            let path = entry?.path();
            if storage::owned(&path)?
                && let Some(name) = path.file_name().and_then(|s| s.to_str())
            {
                files.push(name[9..29].to_owned());
            }
        }
    }
    files.sort_unstable_by(|a, b| b.cmp(a));
    files.truncate(2000);
    let Some(id) = file.or_else(|| files.first().map(String::as_str)) else {
        return Ok(
            json!({"files":[], "file":null, "start":0,"count":0,"marks":[],"events":[],"rows":[]}),
        );
    };
    if !files.iter().any(|s| s == id) {
        return Err(io::Error::other("Запись уже недоступна."));
    }
    let path = dir.join(format!("shiftapp-{id}.csv"));
    if !storage::owned(&path)? {
        return Err(io::Error::other("Запись изменилась."));
    }
    let mut text = String::new();
    fs::File::open(path)?
        .take(storage::PART + 1)
        .read_to_string(&mut text)?;
    if text.len() as u64 > storage::PART {
        return Err(io::Error::other("Файл слишком большой."));
    }
    let mut result = window(&text, at, wide)?;
    result["file"] = json!(id);
    result["files"] = json!(files);
    Ok(result)
}

struct Columns(Vec<(usize, &'static str)>);

impl Columns {
    fn new(header: &str) -> Self {
        Self(
            header
                .trim_end()
                .split(',')
                .take(128)
                .enumerate()
                .filter_map(|(i, key)| FIELDS.iter().find(|&&k| k == key).map(|&k| (i, k)))
                .collect(),
        )
    }

    fn observe(&self, index: &mut Index, at: usize, row: &str) {
        let mut cells = [""; 128];
        for (slot, value) in cells.iter_mut().zip(row.split(',')) {
            *slot = value;
        }
        index.observe(at, |key| {
            self.0
                .iter()
                .find(|(_, k)| *k == key)
                .map(|&(i, _)| cells[i])
        });
    }

    fn row(&self, line: &str) -> Value {
        let cells: Vec<_> = line.split(',').take(128).collect();
        let mut out = json!({});
        for &(i, key) in &self.0 {
            if let Some(cell) = cells.get(i).filter(|s| !s.is_empty()) {
                out[key] = json!(cell);
            }
        }
        out
    }

    fn has(&self, field: &str) -> bool {
        self.0.iter().any(|(_, key)| *key == field)
    }
}

fn window(text: &str, at: Option<usize>, wide: bool) -> io::Result<Value> {
    let mut lines = text.lines();
    let header = lines
        .next()
        .ok_or_else(|| io::Error::other("Пустой журнал."))?;
    let columns = Columns::new(header);
    let valid = lines.filter(|s| {
        (24..=65536).contains(&s.len())
            && s.as_bytes()[10] == b'T'
            && s.as_bytes().get(24) == Some(&b',')
            && !s.chars().any(char::is_control)
    });
    let mut index = Index::default();
    let mut count = 0;
    for row in valid.clone() {
        columns.observe(&mut index, count, row);
        count += 1;
    }
    let focus = at
        .or_else(|| index.marks.back().copied())
        .unwrap_or(count)
        .min(count.saturating_sub(1));
    let size = if wide { WINDOW } else { 121 };
    let mut start = focus
        .saturating_sub(size / 2)
        .min(count.saturating_sub(size));
    let mut page: VecDeque<_> = valid.skip(start).take(size).collect();
    let mut bytes: usize = page.iter().map(|row| row.len()).sum();
    // Keep the requested sample even for large inventories.
    while bytes > MAX_BYTES {
        let removed = if focus - start > page.len() / 2 {
            start += 1;
            page.pop_front()
        } else {
            page.pop_back()
        };
        bytes -= removed.unwrap().len();
    }
    let rows: Vec<_> = page.into_iter().map(|row| columns.row(row)).collect();
    Ok(
        json!({"start":start,"count":count,"marks":index.marks,"rows":rows,
        "events":index.events(0), "has_docker":columns.has("docker"),
        "has_disk":columns.has("disk_c_busy_pct")}),
    )
}

// Live graphs read a bounded tail, never flush or re-scan the growing file.
#[derive(Default)]
pub(super) struct Recent {
    columns: Option<Columns>,
    rows: VecDeque<String>,
    bytes: usize,
    count: usize,
    index: Index,
}

impl Recent {
    pub fn append(&mut self, header: &str, mut row: String) {
        row.pop(); // CSV writer terminates every line with LF.
        self.columns
            .get_or_insert_with(|| Columns::new(header))
            .observe(&mut self.index, self.count, &row);
        self.count += 1;
        self.bytes += row.len();
        self.rows.push_back(row);
        while self.rows.len() > WINDOW || self.bytes > MAX_BYTES {
            self.bytes -= self.rows.pop_front().unwrap().len();
        }
    }

    pub fn read(&self, session: u64, last: Option<u64>, after: usize) -> Value {
        let first = self.count - self.rows.len();
        let start = if last == Some(session) && after <= self.count {
            after.max(first)
        } else {
            first
        };
        let rows: Vec<_> = self
            .rows
            .iter()
            .skip(start - first)
            .map(|row| self.columns.as_ref().unwrap().row(row))
            .collect();
        let marks: Vec<_> = self.index.marks.iter().filter(|&&m| m >= first).collect();
        json!({"file":null,"files":[],"session":session,"first":first,"start":start,
            "count":self.count,"marks":marks,"events":self.index.events(first),
            "has_docker":true, "has_disk":self.columns.as_ref().is_some_and(|c| c.has("disk_c_busy_pct")), "rows":rows})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn frames_round_trip_on_live_and_archived_timeline() {
        let header = "shiftapp_utc,elapsed_ms,game,foreground_exe,fps,frame_us,frame_peak_ms,frame_ago_ms,cpu_pct";
        let line = "2026-12-16T00:01:02.000Z,1000,1,race.exe,25,10000|10000|100000,100,5,87\n";
        let mut live = Recent::default();
        live.append(header, line.to_owned());
        let file = window(&format!("{header}\n{line}"), None, true).unwrap();
        let tail = live.read(1, None, 0);
        assert_eq!(file["events"], tail["events"]);
        assert_eq!(file["rows"], tail["rows"]);
        assert_eq!(tail["events"][0]["kind"], "frame");
        assert_eq!(file["rows"][0]["frame_us"], "10000|10000|100000");
        assert_eq!(file["rows"][0]["cpu_pct"], "87");
    }
    #[test]
    fn old_logs_are_readable_and_paths_are_rejected() {
        let sample = window(
            "shiftapp_utc,elapsed_ms,game,cpu_pct\n2026-12-16T00:01:02.000Z,0,0,12.3\n",
            None,
            false,
        )
        .unwrap();
        assert_eq!(sample["rows"][0]["cpu_pct"], "12.3");
        assert!(
            read(
                Path::new("no-such-recording-dir"),
                Some("../other"),
                None,
                false
            )
            .is_err()
        );
    }
    #[test]
    fn mark_and_end_navigation_are_bounded() {
        let mut csv = "shiftapp_utc,elapsed_ms,game,mark\n".to_owned();
        for i in 0..500 {
            csv.push_str(&format!(
                "2026-12-16T00:01:02.000Z,{i},1,{}\n",
                u8::from(i == 100)
            ));
        }
        let focused = window(&csv, None, false).unwrap();
        assert_eq!(focused["start"], 40);
        assert_eq!(focused["marks"], json!([100]));
        assert_eq!(focused["rows"][60]["mark"], "1");
        assert_eq!(window(&csv, Some(usize::MAX), false).unwrap()["start"], 379);
    }

    #[test]
    fn live_tail_only_sends_new_samples_and_resets_on_restart() {
        let header = "shiftapp_utc,elapsed_ms,game,cpu_pct,gpu_pct,docker\n";
        let mut tail = Recent::default();
        let mut csv = header.to_string();
        for i in 0..400 {
            let row = format!(
                "2026-12-16T00:01:02.000Z,{},0,{},96,empty\n",
                i * 1000,
                if i == 105 { 98 } else { 20 }
            );
            csv.push_str(&row);
            tail.append(header, row);
        }
        let delta = tail.read(42, Some(42), 399);
        assert_eq!(delta["first"], 39);
        assert_eq!(delta["rows"].as_array().unwrap().len(), 1);
        assert_eq!(delta["rows"][0]["docker"], "empty");
        let full = tail.read(43, Some(42), 399);
        assert_eq!(full["rows"].as_array().unwrap().len(), WINDOW);
        let file = window(&csv, Some(399), true).unwrap();
        assert_eq!(file["rows"], full["rows"]);
        assert_eq!(file["has_disk"], false);
        assert_eq!(full["has_disk"], false);
        assert!(file["rows"][0].get("disk_c_busy_pct").is_none());
        assert_eq!(file["events"][1]["at"], 105);
        assert_eq!(delta["events"][0]["kind"], "cpu");
    }

    #[test]
    fn large_recordings_keep_requested_sample_within_payload_limit() {
        let mut csv = String::from("shiftapp_utc,elapsed_ms,game,docker\n");
        for i in 0..80 {
            csv.push_str(&format!(
                "2026-12-16T00:01:02.000Z,{i},0,{}\n",
                "a".repeat(40000)
            ));
        }
        for at in [0, 35, 79] {
            let page = window(&csv, Some(at), true).unwrap();
            let offset = at - page["start"].as_u64().unwrap() as usize;
            assert_eq!(page["rows"][offset]["elapsed_ms"], at.to_string());
            assert!(page.to_string().len() < 3 << 20);
        }
    }
}
