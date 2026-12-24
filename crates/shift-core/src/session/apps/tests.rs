use super::*;
use crate::{
    config::Config,
    session::{Action, Rules, Session},
};
use std::{
    fs,
    io::Read,
    os::windows::io::AsRawHandle,
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicUsize, Ordering},
};
use windows::Win32::{
    Foundation::HANDLE,
    System::Threading::{
        ABOVE_NORMAL_PRIORITY_CLASS, BELOW_NORMAL_PRIORITY_CLASS, GetPriorityClass,
        NORMAL_PRIORITY_CLASS, PROCESS_CREATION_FLAGS, SetPriorityClass,
    },
};

#[test]
fn fixture_process() {
    if std::env::var_os("SHIFTAPP_FIXTURE_CHILD").is_some() {
        let _ = std::io::stdin().read(&mut [0u8; 1]);
    }
}

struct Sandbox {
    cfg: Config,
    exe: PathBuf,
    children: Vec<Child>,
}
impl Sandbox {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "shift-app-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        let exe = dir.join("shiftapp-fixture.exe");
        fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
        Self {
            cfg: Config {
                dir,
                test: true,
                test_shift: false,
                pid: None,
                project: None,
                inventory: None,
            },
            exe,
            children: vec![],
        }
    }
    fn start(&mut self, other: bool) -> usize {
        let mut exe = self.exe.clone();
        if other {
            let dir = self.cfg.dir.join("other");
            fs::create_dir(&dir).unwrap();
            exe = dir.join(label(&self.exe));
            fs::copy(&self.exe, &exe).unwrap();
        }
        let mut child = Command::new(exe)
            .args(["--exact", "session::apps::tests::fixture_process"])
            .env("SHIFTAPP_FIXTURE_CHILD", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        std::thread::sleep(Duration::from_millis(60));
        assert!(child.try_wait().unwrap().is_none());
        let i = self.children.len();
        self.children.push(child);
        self.set(i, NORMAL_PRIORITY_CLASS);
        i
    }
    fn set(&self, i: usize, p: PROCESS_CREATION_FLAGS) {
        // SAFETY: only the sandbox's own live child, retained by self.
        unsafe { SetPriorityClass(HANDLE(self.children[i].as_raw_handle()), p) }.unwrap();
    }
    fn priority(&self, i: usize) -> PROCESS_CREATION_FLAGS {
        // SAFETY: owned sandbox child handle remains live for this call.
        PROCESS_CREATION_FLAGS(unsafe {
            GetPriorityClass(HANDLE(self.children[i].as_raw_handle()))
        })
    }
    fn rules(&self, mode: Mode) -> Vec<Rule> {
        vec![Rule {
            path: self.exe.clone(),
            mode,
        }]
    }
    fn manager(&self) -> Manager {
        let mut m = Manager::new(&self.cfg.dir, true);
        m.work().unwrap();
        m
    }
}
impl Drop for Sandbox {
    fn drop(&mut self) {
        for child in &mut self.children {
            drop(child.stdin.take());
            child.wait().unwrap();
        }
        fs::remove_dir_all(&self.cfg.dir).unwrap();
    }
}

#[test]
fn saved_rule_alone_handles_restart_late_instances_and_manual_changes() {
    let mut env = Sandbox::new();
    let a = env.start(false);
    let sibling = env.start(true);
    let rules = env.rules(Mode::Low);
    {
        let (mut s, _) = Session::open(&env.cfg);
        assert!(s.apply(Action::Applications(rules.clone())).error.is_none());
        let games = Rules {
            enabled: true,
            paths: vec![env.exe.clone()],
        };
        assert!(s.apply(Action::Configure(games)).error.is_some());
        assert!(s.poll_after().is_none());
    }
    let (mut s, initial) = Session::open(&env.cfg);
    assert!(initial.has_targets());
    assert_eq!(initial.apps.rules, rules);
    env.set(a, ABOVE_NORMAL_PRIORITY_CLASS);
    let state = s.apply(Action::Game);
    assert!(state.active && state.error.is_none(), "{:?}", state.error);
    assert_eq!(state.apps.low.len(), 1);
    assert_eq!(env.priority(a), BELOW_NORMAL_PRIORITY_CLASS);
    assert_eq!(env.priority(sibling), NORMAL_PRIORITY_CLASS);
    assert!(s.apply(Action::Applications(vec![])).error.is_some());
    let b = env.start(false);
    s.apps.due = Some(Instant::now());
    assert_eq!(s.observe().unwrap().apps.low.len(), 2);
    assert_eq!(env.priority(b), BELOW_NORMAL_PRIORITY_CLASS);
    env.set(b, ABOVE_NORMAL_PRIORITY_CLASS);
    s.apps.due = Some(Instant::now());
    assert!(s.observe().is_none());
    let state = s.apply(Action::Work);
    assert!(!state.active && state.error.is_none());
    assert_eq!(env.priority(a), ABOVE_NORMAL_PRIORITY_CLASS);
    assert_eq!(env.priority(b), ABOVE_NORMAL_PRIORITY_CLASS);
    assert!(s.poll_after().is_none());
    assert!(s.apply(Action::Game).active);
    drop(s);
    assert_eq!(env.priority(a), ABOVE_NORMAL_PRIORITY_CLASS);
    let (mut s, _) = Session::open(&env.cfg);
    assert!(!s.apply(Action::Applications(vec![])).has_targets());
    drop(s);
    assert!(Session::open(&env.cfg).1.apps.rules.is_empty());
}

#[test]
fn recovery_matches_full_lifetime_and_never_claims_preexisting_settings() {
    let mut env = Sandbox::new();
    let a = env.start(false);
    let b = env.start(false);
    env.set(b, BELOW_NORMAL_PRIORITY_CLASS);
    let mut m = env.manager();
    m.rules = env.rules(Mode::Low);
    m.start().unwrap();
    assert_eq!(m.pending.len(), 1);
    assert_eq!(env.priority(a), BELOW_NORMAL_PRIORITY_CLASS);
    let mut stale = m.pending.clone();
    drop(m); // Simulate a lost writer after applying the change.
    let mut recovered = env.manager();
    assert_eq!(env.priority(a), NORMAL_PRIORITY_CLASS);
    assert_eq!(env.priority(b), BELOW_NORMAL_PRIORITY_CLASS);
    stale[0].key.1 += 1;
    env.set(a, BELOW_NORMAL_PRIORITY_CLASS);
    settings::store(&env.cfg.dir, JOURNAL, &stale).unwrap();
    recovered.recovering = true;
    recovered.work().unwrap();
    assert_eq!(env.priority(a), BELOW_NORMAL_PRIORITY_CLASS);
}

#[test]
fn eco_roundtrip_if_supported_keeps_priority_intact() {
    let mut env = Sandbox::new();
    let a = env.start(false);
    let mut m = env.manager();
    let Some(item) = m
        .scope
        .catalog(&[])
        .unwrap()
        .into_iter()
        .find(|i| i.path == env.exe)
    else {
        panic!("missing fixture")
    };
    if !item.eco {
        assert!(m.configure(env.rules(Mode::Eco), &[]).is_err());
        return;
    }
    m.rules = env.rules(Mode::Eco);
    m.start().unwrap();
    assert!(
        m.report.rows().iter().all(|row| row.ok),
        "{:?}",
        m.report.rows()
    );
    assert_eq!(env.priority(a), NORMAL_PRIORITY_CLASS);
    assert_eq!(m.status().eco.len(), m.pending.len());
    m.work().unwrap();
    assert_eq!(env.priority(a), NORMAL_PRIORITY_CLASS);
}

#[test]
fn deny_unknown_games_duplicates_and_corrupt_journal() {
    for exe in [
        "game.exe",
        "WhiteVPN.exe",
        "MsMpEng.exe",
        "explorer.exe",
        "ShiftApp.exe",
        "node.exe",
    ] {
        assert!(!apps::supported(exe));
    }
    assert!(apps::supported("Code.EXE"));
    let env = Sandbox::new();
    let mut m = env.manager();
    let rules = env.rules(Mode::Low);
    assert!(m.validate(&rules, std::slice::from_ref(&env.exe)).is_err());
    assert!(
        m.validate(&[rules[0].clone(), rules[0].clone()], &[])
            .is_err()
    );
    assert!(m.configure(rules, &[]).is_err());
    fs::write(env.cfg.dir.join(JOURNAL), b"not JSON").unwrap();
    let (mut session, state) = Session::open(&env.cfg);
    assert!(state.error.is_some());
    assert!(session.apply(Action::Game).error.is_some());
    assert_eq!(fs::read(env.cfg.dir.join(JOURNAL)).unwrap(), b"not JSON");
}

#[test]
fn a_manual_edit_during_preparation_is_not_ours_to_restore() {
    let mut env = Sandbox::new();
    let a = env.start(false);
    let mut m = env.manager();
    let key = m
        .scan
        .keys(|_| true)
        .unwrap()
        .into_iter()
        .find(|k| k.0 == env.children[a].id())
        .unwrap();
    let h = m.scan.open(key, true).unwrap();
    let original = h.original(Mode::Low).unwrap().unwrap();
    m.pending.push(Entry {
        key,
        path: h.path.clone(),
        original,
    });
    settings::store(&env.cfg.dir, JOURNAL, &m.pending).unwrap();
    env.set(a, BELOW_NORMAL_PRIORITY_CLASS);
    m.apply_prepared(vec![(h, key, "fixture".into(), original)])
        .unwrap();
    assert!(m.pending.is_empty());
    drop(m);
    assert!(env.manager().recovered());
    assert_eq!(env.priority(a), BELOW_NORMAL_PRIORITY_CLASS);
}

#[test]
fn no_change_if_journal_cannot_be_saved() {
    let mut env = Sandbox::new();
    let a = env.start(false);
    let mut m = env.manager();
    m.rules = env.rules(Mode::Low);
    fs::create_dir(env.cfg.dir.join(JOURNAL)).unwrap();
    assert!(m.start().is_err());
    assert_eq!(env.priority(a), NORMAL_PRIORITY_CLASS);
}
