use crate::session::State;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Item {
    More,
    Close,
    Work,
    Game,
    Projects,
    Group,
    Review,
    Awake,
    Timer(super::timer::Key),
    Exit,
}
use Item::*;

const ITEMS: [Item; 9] = [
    Work, Game, Projects, Group, Review, Awake, Exit, More, Close,
];

#[derive(Default, Clone, PartialEq, Eq)]
pub(super) struct View {
    pub timer: super::timer::Editor,
    pub dpi: u32,
    pub light: bool,
    pub active: bool,
    pub busy: bool,
    pub opening: bool,
    pub count: usize,
    pub automatic: bool,
    pub status: String,
    pub cpu: Option<u32>,
    pub ram: Option<u32>,
    pub hover: Option<Item>,
    pub focus: Option<Item>,
}

impl View {
    pub fn sync(&mut self, state: &State, busy: bool) {
        self.timer.status = state.agents.awake();
        self.active = state.active;
        self.busy = busy;
        self.automatic = state.policies.any() || state.agents.enabled();
        self.count = state.members.len().max(state.roots.len())
            + state.docker.items.len()
            + state.apps.rules.len();
        self.status = if busy {
            "Применяем изменения…".into()
        } else if let Some(message) = state.error.as_deref() {
            message.lines().next().unwrap_or("Ошибка").to_owned()
        } else if !state.apps.rules.is_empty() && state.active {
            format!(
                "Процессы · {}   Docker · {}",
                state.pending_count + state.apps.low.len() + state.apps.eco.len(),
                state.docker.pending
            )
        } else if !state.apps.rules.is_empty()
            && !state.policies.any()
            && state.members.is_empty()
            && state.docker.items.is_empty()
        {
            format!("Правил приложений · {}", state.apps.rules.len())
        } else if state.agents.enabled() && self.count == 0 && !state.policies.any() {
            if state.active {
                "Тяжёлые задачи отложены".into()
            } else {
                "ИИ-агенты · по нагрузке".into()
            }
        } else if state.policies.any() && state.active {
            format!(
                "Процессы · {}   Docker · {}",
                state.pending_count, state.docker.pending
            )
        } else if state.active && state.automatic > 0 {
            format!(
                "Приоритет снижен · {} · авто {}",
                state.pending_count, state.automatic
            )
        } else if state.active
            && !state.roots.is_empty()
            && state.pending_count == 0
            && state.docker.pending == 0
        {
            "Ждём новые сборки и тесты".into()
        } else if state.active && state.docker.pending > 0 {
            format!(
                "Процессы · {}   Docker · {}",
                state.pending_count, state.docker.pending
            )
        } else if state.active {
            format!("Приоритет снижен · {}", processes(state.pending_count))
        } else if let Some(pid) = state.completed {
            format!("Сервер с PID {pid} завершён")
        } else if state.policies.any() {
            state.policies.label().into()
        } else if !state.docker.items.is_empty() {
            format!(
                "Процессы · {}   Docker · {}",
                state.members.len(),
                state.docker.items.len()
            )
        } else if self.count == 0 {
            "Выбери процессы в «Игровой группе»".into()
        } else {
            "Исходные приоритеты".into()
        };
        if self.focus.is_some_and(|item| !self.enabled(item)) {
            self.focus = None
        }
    }

    pub fn enabled(&self, item: Item) -> bool {
        if item == Close {
            return true;
        }
        if self.busy {
            return false;
        }
        if self.timer.open {
            use super::timer::Key::*;
            return match item {
                Timer(Stop) => self.timer.status.active,
                Timer(Forever) => {
                    !self.timer.status.active || self.timer.status.remaining_seconds.is_some()
                }
                Timer(Hours(_, extend)) => extend == self.timer.status.remaining_seconds.is_some(),
                Timer(_) => true,
                _ => false,
            };
        }
        !matches!(item, Timer(_)) && (item != Game || self.automatic || self.count > 0)
    }

    pub fn hit(&self, x: i32, y: i32) -> Option<Item> {
        let units = |px: i32| (px * 96).div_euclid(self.dpi.max(1) as i32);
        if self.timer.open {
            return self
                .timer
                .hit(units(x), units(y))
                .filter(|&item| self.enabled(item));
        }
        let hit = match (units(x), units(y)) {
            (268..300, 13..47) => More,
            (301..335, 13..47) => Close,
            (23..174, 68..108) => Work,
            (178..329, 68..108) => Game,
            (14..338, 211..251) => Projects,
            (14..338, 251..291) => Group,
            (14..338, 291..331) => Review,
            (14..338, 331..371) => Awake,
            (14..338, 391..431) => Exit,
            _ => return None,
        };
        self.enabled(hit).then_some(hit)
    }
    pub fn advance(&self, back: bool) -> Option<Item> {
        let controls = self.timer.controls().map(|(item, _)| item);
        let items: &[Item] = if self.timer.open { &controls } else { &ITEMS };
        let index = self
            .focus
            .and_then(|i| items.iter().position(|&x| x == i))
            .unwrap_or(if back { 0 } else { items.len() - 1 });
        (1..=items.len())
            .map(|n| {
                let delta = if back { items.len() - n } else { n };
                items[(index + delta) % items.len()]
            })
            .find(|&item| self.enabled(item))
    }
}

fn processes(n: usize) -> String {
    let noun = match (n % 100, n % 10) {
        (11..=14, _) => "процессов",
        (_, 1) => "процесс",
        (_, 2..=4) => "процесса",
        _ => "процессов",
    };
    format!("{n} {noun}")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dpi_and_disabled_targets_share_hit_testing() {
        for dpi in [96, 120, 144, 192] {
            let p = |x: i32| x * dpi / 96;
            let mut view = View {
                dpi: dpi as u32,
                ..Default::default()
            };
            assert_eq!(view.hit(p(64), p(80)), Some(Work));
            assert_eq!(view.hit(p(240), p(80)), None);
            view.focus = Some(Work);
            assert_eq!(view.advance(false), Some(Projects));
            view.count = 1;
            assert_eq!(view.hit(p(240), p(80)), Some(Game));
            assert_eq!(view.advance(false), Some(Game));
            assert_eq!(view.hit(-1, 0), None);
            assert_eq!(view.hit(p(20), p(269)), Some(Group));
            assert_eq!(view.hit(p(20), p(311)), Some(Review));
            assert_eq!(view.hit(p(20), p(351)), Some(Awake));
            assert_eq!(view.hit(p(20), p(411)), Some(Exit));
            view.busy = true;
            assert_eq!(view.hit(p(20), p(371)), None);
            assert_eq!(view.advance(true), Some(Close));
        }
    }
    #[test]
    fn status_and_group_follow_real_profile_state() {
        let mut v = View::default();
        let s = State {
            active: true,
            members: vec![(1, 100); 3],
            pending_count: 3,
            ..Default::default()
        };
        v.sync(&s, false);
        assert_eq!(v.count, 3);
        assert!(v.status.contains("3 процесса"));
        assert_eq!(processes(12), "12 процессов");
        assert_eq!(processes(21), "21 процесс");
        v.sync(&State::default(), false);
        assert!(!v.active && !v.enabled(Game));
    }
}
