//! Last switch plus subsequent watcher events. Never written to a journal.
use super::Target;

#[derive(Clone, serde::Serialize, Debug)]
pub struct Outcome {
    pub target: String,
    pub message: String,
    pub ok: bool,
}

#[derive(Default)]
pub struct Report(Vec<Outcome>);
impl Report {
    pub fn add(&mut self, target: String, result: Result<&str, &str>) {
        if self.0.len() >= 256 {
            self.0.remove(0);
        }
        self.0.push(Outcome {
            target,
            ok: result.is_ok(),
            message: result.unwrap_or_else(|s| s).to_string(),
        });
    }
    pub(super) fn process(&mut self, target: Target, result: Result<&str, &str>) {
        self.add(format!("PID {}", target.pid), result);
    }
    pub fn clear(&mut self) {
        self.0.clear();
    }
    pub fn rows(&self) -> &[Outcome] {
        &self.0
    }
}
