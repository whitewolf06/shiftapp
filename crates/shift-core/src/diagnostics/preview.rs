//! Two manual measurements. Never start the recorder, a timer or an action on a target.
use super::{Context, State, sensors::Sensors};
use serde_json::{Value, json};
use std::{sync::Mutex, thread, time::Duration};

pub(crate) fn preview(
    state: &State,
    isolated: bool,
    respond: impl FnOnce(Result<Value, String>) + Send + 'static,
) {
    static BUSY: Mutex<()> = Mutex::new(());
    let context = Context::from(state);
    let since = state.game_since.clone();
    thread::spawn(move || {
        let Ok(_guard) = BUSY.try_lock() else {
            return respond(Err("Замер уже идёт.".into()));
        };
        let measure = || {
            let mut sensors = Sensors::new();
            sensors.sample(&context);
            thread::sleep(Duration::from_millis(800));
            sensors.sample(&context).outside
        };
        let (outside, docker) = match context.docker().filter(|_| !isolated) {
            Some(rules) => crate::docker::stats::recording::once(&rules, measure),
            None => (measure(), "unavailable".to_owned()),
        };
        respond(Ok(
            json!({"game_since":since,"outside":outside,"outside_docker":docker}),
        ));
    });
}
