//! Offer one complete recording sample to a matching panel inventory.
//! Never share baselines, calculated percentages or control-plane decisions.
use super::{Container, Samples, api::Summary};
use std::{
    sync::{Arc, Mutex, Weak},
    time::{Duration, Instant},
};

struct Snapshot {
    began: Instant,
    paused: std::collections::HashMap<String, bool>,
    samples: Samples,
}

#[derive(Default)]
pub(super) struct Slot(Mutex<Option<Snapshot>>);
static CURRENT: Mutex<Weak<Slot>> = Mutex::new(Weak::new());

impl Slot {
    pub fn register() -> Arc<Self> {
        let slot = Arc::new(Self::default());
        *CURRENT.lock().unwrap() = Arc::downgrade(&slot);
        slot
    }

    pub fn publish(&self, began: Instant, list: &[Summary], samples: &Samples) {
        let mut dest = self.0.lock().unwrap();
        *dest = None;
        if samples.is_empty()
            || list.len() != samples.len()
            || !list.iter().all(|s| {
                samples.contains_key(&s.id) && matches!(s.state.as_str(), "running" | "paused")
            })
        {
            return;
        }
        *dest = Some(Snapshot {
            began,
            paused: list
                .iter()
                .map(|s| (s.id.clone(), s.state == "paused"))
                .collect(),
            samples: samples.clone(),
        });
    }

    fn matching(&self, list: &[Container], after: Instant, now: Instant) -> Option<Samples> {
        let data = self.0.lock().unwrap();
        let snap = data.as_ref()?;
        if snap.began <= after
            || now.saturating_duration_since(snap.began) > Duration::from_secs(2)
            || list.len() != snap.samples.len()
            || !list
                .iter()
                .all(|c| c.running && snap.paused.get(&c.id) == Some(&c.paused))
        {
            return None;
        }
        Some(snap.samples.clone())
    }
}

// A panel monitor belongs to one inspected inventory. A new inventory (including
// a restarted container) never reuses stats captured before that inspection.
pub(super) struct Consumer(Instant);
impl Default for Consumer {
    fn default() -> Self {
        Self(Instant::now())
    }
}
impl Consumer {
    pub fn read(&mut self, list: &[Container], deadline: Instant) -> Result<Samples, String> {
        let slot = CURRENT.lock().unwrap().upgrade();
        let previous = self.0;
        self.0 = Instant::now();
        if let Some(data) = slot.and_then(|s| s.matching(list, previous, self.0)) {
            return Ok(data);
        }
        let ids = list
            .iter()
            .filter(|c| c.running)
            .map(|c| c.id.as_str())
            .collect::<Vec<_>>();
        let result = super::read(&ids, deadline);
        self.0 = Instant::now();
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docker::stats::tests::{row, samples};
    #[test]
    fn only_complete_fresh_matching_snapshots_cross_consumers() {
        let s = Slot::default();
        let now = Instant::now();
        let after = now - Duration::from_secs(1);
        let mut list = [row()];
        let rows: Vec<Summary> =
            serde_json::from_value(serde_json::json!([{"Id":list[0].id,"State":"running"}]))
                .unwrap();
        s.publish(now, &rows, &samples(now, 100, 2));
        assert!(s.matching(&list, after, now).is_some());
        assert!(s.matching(&list, now, now).is_none());
        assert!(
            s.matching(&list, after, now + Duration::from_secs(3))
                .is_none()
        );
        list[0].paused = true;
        assert!(s.matching(&list, after, now).is_none());
        list[0].paused = false;
        s.publish(now, &rows, &Samples::new());
        assert!(s.matching(&list, after, now).is_none());
    }
}
