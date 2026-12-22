//! Versioned Docker Desktop Engine API. Resource identifiers and actions are
//! validated locally. Never send client-supplied endpoints, URLs or JSON.
use super::{Backend, Change, Container, Listed, http, pipe};
use serde::Deserialize;
use std::{
    collections::BTreeSet,
    thread,
    time::{Duration, Instant},
};

pub(super) struct Desktop;
const INVALID: &str = "Неполный ответ Docker. Проверь Docker Desktop и обнови список.";
const FAILED: &str = "Не удалось выполнить запрос. Проверь Docker Desktop в режиме Linux.";

fn request(method: &str, path: &str, body: &str) -> Result<(u16, Vec<u8>), String> {
    request_until(method, path, body, None)
}

fn request_until(
    method: &str,
    path: &str,
    body: &str,
    limit: Option<Instant>,
) -> Result<(u16, Vec<u8>), String> {
    let query = format!(
        "{method} /v1.47/containers/{path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    http::parse(&pipe::exchange(query.as_bytes(), limit)?)
}

fn full_id(id: &str) -> bool {
    id.len() == 64
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
}

#[derive(Deserialize)]
struct Id {
    #[serde(rename = "Id")]
    id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct Summary {
    pub id: String,
    pub state: String,
    #[serde(default)]
    pub names: Vec<String>,
    labels: Option<Labels>,
}

#[derive(Deserialize)]
struct Labels {
    #[serde(rename = "com.docker.compose.project")]
    project: Option<String>,
}

pub(super) fn safe_label(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
}

impl Summary {
    pub fn project(&self) -> Option<&str> {
        self.labels
            .as_ref()?
            .project
            .as_deref()
            .filter(|s| s.len() <= 128 && safe_label(s))
    }
}

pub(super) fn summaries(limit: Option<Instant>) -> Result<Vec<Summary>, String> {
    let (status, body) = request_until("GET", "json?all=0", "", limit)?;
    if status != 200 {
        return Err(FAILED.into());
    }
    serde_json::from_slice(&body).map_err(|_| INVALID.into())
}

pub(super) fn inventory() -> Result<Vec<Listed>, String> {
    let rows = summaries(None)?;
    let ids = rows.iter().map(|r| r.id.clone()).collect::<Vec<_>>();
    let mut result = Desktop.inspect(&ids)?;
    result.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(result
        .into_iter()
        .map(|container| {
            let project = rows
                .iter()
                .find(|r| r.id == container.id)
                .and_then(Summary::project)
                .map(str::to_owned);
            Listed { container, project }
        })
        .collect())
}

pub(super) fn check_members(list: &[Container]) -> Result<(), String> {
    let rows = summaries(None)?;
    if list.len() != rows.len()
        || !list.iter().all(|c| {
            rows.iter().any(|r| {
                r.id == c.id
                    && c.paused == (r.state == "paused")
                    && c.running == matches!(r.state.as_str(), "running" | "paused")
            })
        })
    {
        return Err("Состав Docker изменился. Обнови список.".into());
    }
    Ok(())
}

pub(super) fn counters(id: &str, deadline: Instant) -> Option<Vec<u8>> {
    if !full_id(id) {
        return None;
    }
    let path = format!("{id}/stats?stream=false&one-shot=true");
    let (status, data) = request_until("GET", &path, "", Some(deadline)).ok()?;
    (status == 200).then_some(data)
}

// Deserialize only the required fields. Inspect can also contain environment
// variables. No raw response is cached, returned to the UI or included in errors.
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Info {
    id: String,
    name: String,
    state: State,
    host_config: Resources,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct State {
    running: bool,
    paused: bool,
    dead: bool,
    restarting: bool,
    started_at: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Resources {
    nano_cpus: i64,
    cpu_quota: i64,
    cpu_period: i64,
}

fn parse_info(id: &str, bytes: &[u8]) -> Result<Container, String> {
    let dto: Info = serde_json::from_slice(bytes).map_err(|_| INVALID)?;
    let Some(name) = dto.name.strip_prefix('/') else {
        return Err(INVALID.into());
    };
    if id != dto.id || dto.state.started_at.is_empty() || !safe_label(name) {
        return Err(INVALID.into());
    }
    Ok(Container {
        id: dto.id,
        name: name.into(),
        started: dto.state.started_at,
        running: dto.state.running && !dto.state.restarting && !dto.state.dead,
        paused: dto.state.paused,
        nano: dto.host_config.nano_cpus,
        quota: dto.host_config.cpu_quota,
        period: dto.host_config.cpu_period,
    })
}

fn inspect(id: &str) -> Result<Option<Container>, String> {
    inspect_until(id, None)
}

pub(super) fn inspect_until(
    id: &str,
    deadline: Option<Instant>,
) -> Result<Option<Container>, String> {
    let (status, bytes) = request_until("GET", &format!("{id}/json"), "", deadline)?;
    match status {
        200 => parse_info(id, &bytes).map(Some),
        404 => Ok(None),
        _ => Err(FAILED.into()),
    }
}

fn action(change: Change) -> Result<(&'static str, String, u16), String> {
    let body = match change {
        Change::Pause => return Ok(("pause", String::new(), 204)),
        Change::Resume => return Ok(("unpause", String::new(), 204)),
        Change::Nano(n) if n > 0 => serde_json::json!({"NanoCpus":n}),
        Change::Quota { quota, period }
            if (quota == -1 || quota >= 1000)
                && (period == 0 || (1000..=1_000_000).contains(&period)) =>
        {
            let mut body = serde_json::json!({"CpuQuota":quota});
            if period != 0 {
                body["CpuPeriod"] = period.into();
            }
            body
        }
        _ => return Err("Проверь лимит CPU.".into()),
    };
    Ok(("update", body.to_string(), 200))
}

impl Backend for Desktop {
    fn inspect(&self, ids: &[String]) -> Result<Vec<Container>, String> {
        let mut seen = BTreeSet::new();
        if ids.len() > 256 || !ids.iter().all(|id| full_id(id) && seen.insert(id)) {
            return Err("Не удалось проверить состав контейнеров Docker.".into());
        }
        let start = Instant::now();
        let mut items = Vec::with_capacity(ids.len());
        let mut missing = false;
        for group in ids.chunks(6) {
            if start.elapsed() > Duration::from_secs(6) {
                return Err("Docker долго отвечает. Обнови список.".into());
            }
            thread::scope(|scope| -> Result<(), String> {
                let mut jobs = Vec::new();
                for id in group {
                    jobs.push(
                        thread::Builder::new()
                            .spawn_scoped(scope, move || inspect(id))
                            .map_err(|_| FAILED)?,
                    );
                }
                for job in jobs {
                    if let Some(item) = job.join().map_err(|_| FAILED)?? {
                        items.push(item);
                    } else {
                        missing = true;
                    }
                }
                Ok(())
            })?;
        }
        if missing {
            // Confirm absence before dropping a pending restore (e.g. API
            // version mismatches and transient errors are not deletions).
            let (status, body) = request("GET", "json?all=1", "")?;
            if status != 200 {
                return Err(FAILED.into());
            }
            let known: Vec<Id> = serde_json::from_slice(&body).map_err(|_| INVALID)?;
            if known
                .iter()
                .any(|c| seen.contains(&c.id) && !items.iter().any(|r| r.id == c.id))
            {
                return Err(INVALID.into());
            }
        }
        Ok(items)
    }

    fn apply(&self, id: &str, change: Change) -> Result<(), String> {
        if !full_id(id) {
            return Err(INVALID.into());
        }
        let (operation, body, expected) = action(change)?;
        let (status, _) = request("POST", &format!("{id}/{operation}"), &body)?;
        if status != expected {
            return Err(format!(
                "Docker отклонил изменение (HTTP {status}). Проверь состояние контейнера."
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn id_and_payload_boundaries() {
        assert!(!full_id("redis"));
        assert!(!full_id(&"x".repeat(64)));
        assert_eq!(
            action(Change::Quota {
                quota: -1,
                period: 0
            })
            .unwrap()
            .1,
            r#"{"CpuQuota":-1}"#
        );
        assert!(action(Change::Nano(0)).is_err());
        assert_eq!(
            action(Change::Nano(500_000_000)).unwrap().1,
            r#"{"NanoCpus":500000000}"#
        );
        assert!(parse_info("id", br#"{"Id":"id","Config":{"Env":["secret"]}}"#).is_err());
    }
    #[test]
    #[ignore = "requires local Docker Desktop"]
    fn probe_local_inventory() {
        let start = Instant::now();
        let list = inventory().unwrap();
        println!("{} containers, {:?}", list.len(), start.elapsed());
        assert!(list.iter().all(|i| full_id(&i.container.id)));
        assert!(Desktop.inspect(&["0".repeat(64)]).unwrap().is_empty());
    }
}
