//! Read only ShiftApp CSVs in the configured directory. Keep each response bounded.
use super::storage;
use serde_json::{Value, json};
use std::{
    fs,
    io::{self, Read},
    path::Path,
};

const WINDOW: usize = 121;
const FIELDS: &[&str] = &[
    "shiftapp_utc",
    "elapsed_ms",
    "docker",
    "docker_elapsed_ms",
    "game",
    "mark",
    "cpu_pct",
    "gpu_pct",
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
    "branches",
    "growth",
];

pub(super) fn read(dir: &Path, file: Option<&str>, at: Option<usize>) -> io::Result<Value> {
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
        return Ok(json!({"files":[], "file":null, "start":0,"count":0,"marks":[],"rows":[]}));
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
    let mut result = window(&text, at)?;
    result["file"] = json!(id);
    result["files"] = json!(files);
    Ok(result)
}

fn window(text: &str, at: Option<usize>) -> io::Result<Value> {
    let mut lines = text.lines();
    let header = lines
        .next()
        .ok_or_else(|| io::Error::other("Пустой журнал."))?;
    let names: Vec<_> = header.split(',').take(128).collect();
    let fields: Vec<_> = FIELDS
        .iter()
        .filter_map(|&k| names.iter().position(|n| n == &k).map(|i| (i, k)))
        .collect();
    let flag = names.iter().position(|n| *n == "mark");
    let valid =
        lines.filter(|s| s.len() >= 24 && s.len() <= 65536 && s.as_bytes().get(10) == Some(&b'T'));
    let mut marks = std::collections::VecDeque::new();
    let mut count = 0;
    for row in valid.clone() {
        if flag.is_some_and(|i| row.split(',').nth(i) == Some("1")) {
            if marks.len() == 1024 {
                marks.pop_front();
            }
            marks.push_back(count);
        }
        count += 1;
    }
    let focus = at.or_else(|| marks.back().copied()).unwrap_or(count);
    let start = focus
        .saturating_sub(WINDOW / 2)
        .min(count.saturating_sub(WINDOW));
    let rows: Vec<_> = valid
        .skip(start)
        .take(WINDOW)
        .map(|row| {
            let v: Vec<_> = row.split(',').take(names.len()).collect();
            let mut out = json!({});
            for &(i, name) in &fields {
                if let Some(cell) = v.get(i).filter(|s| !s.is_empty()) {
                    out[name] = json!(cell);
                }
            }
            out
        })
        .collect();
    Ok(json!({"start":start,"count":count,"marks":marks,"rows":rows}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_logs_are_readable_and_paths_are_rejected() {
        let sample = window(
            "shiftapp_utc,elapsed_ms,game,cpu_pct\n2026-12-16T00:01:02.000Z,0,0,12.3\n",
            None,
        )
        .unwrap();
        assert_eq!(sample["rows"][0]["cpu_pct"], "12.3");
        assert!(read(Path::new("no-such-recording-dir"), Some("../other"), None).is_err());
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
        let focused = window(&csv, None).unwrap();
        assert_eq!(focused["start"], 40);
        assert_eq!(focused["marks"], json!([100]));
        assert_eq!(focused["rows"][60]["mark"], "1");
        assert_eq!(window(&csv, Some(usize::MAX)).unwrap()["start"], 379);
    }
}
