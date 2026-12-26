//! Two independent, real MCP stdio clients. No installed app, games or working services involved.
#[path = "agents/priority.rs"]
mod priority;
use serde_json::{Value, json};
use shift_core::agents::{Budget, Load, channel};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, ChildStdout, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
    },
    thread,
    time::Instant,
};

struct Client {
    child: Child,
    output: BufReader<ChildStdout>,
}
impl Client {
    fn new(dir: &Path, name: &str) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_shift-mcp"))
            .arg("--test-dir")
            .arg(dir)
            .arg("--ensure-skill")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        let mut c = Self { child, output };
        let init=c.request("initialize",json!({"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":name,"version":"1"}}));
        assert_eq!(init["serverInfo"]["name"], "shiftapp");
        writeln!(
            c.child.stdin.as_mut().unwrap(),
            "{}",
            json!({"jsonrpc":"2.0","method":"notifications/initialized"})
        )
        .unwrap();
        assert_eq!(
            c.request("tools/list", json!({}))["tools"]
                .as_array()
                .unwrap()
                .len(),
            5
        );
        c
    }
    fn request(&mut self, method: &str, params: Value) -> Value {
        writeln!(
            self.child.stdin.as_mut().unwrap(),
            "{}",
            json!({"jsonrpc":"2.0","id":1,"method":method,"params":params})
        )
        .unwrap();
        let mut line = String::new();
        self.output.read_line(&mut line).unwrap();
        let data: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(data["id"], 1);
        assert!(data.get("error").is_none(), "{data}");
        data["result"].clone()
    }
    fn invoke(&mut self, name: &str, args: Value) -> Value {
        self.request("tools/call", json!({"name":name,"arguments":args}))["structuredContent"]
            .clone()
    }
    fn build(&mut self, job: &str) -> Value {
        self.invoke(
            "request_resources",
            json!({"project":"test","job":job,"operation":"build","workers":4,"ram_mib":2048}),
        )
    }
}
impl Drop for Client {
    fn drop(&mut self) {
        drop(self.child.stdin.take());
        let _ = self.child.wait();
    }
}

#[test]
fn concurrent_clients_share_one_budget_and_never_poll() {
    let dir = std::env::temp_dir().join(channel::identifier().unwrap());
    fs::create_dir(&dir).unwrap();
    let count = Arc::new(AtomicUsize::new(0));
    let calls = count.clone();
    let mut b = Budget::default();
    let mode = Arc::new(AtomicBool::new(false));
    let game = mode.clone();
    let server = channel::Server::start(&dir, move |p| {
        calls.fetch_add(1, SeqCst);
        b.game = game.load(SeqCst);
        b.handle(
            &p,
            Some(Load {
                cores: 8,
                cpu_percent: 25,
                free_mib: 16384,
            }),
            Instant::now(),
        )
        .unwrap()
    })
    .unwrap();
    let mut a = Client::new(&dir, "Codex");
    let skill = dir.join("test-home/.agents/skills/shiftapp/SKILL.md");
    let initial = fs::read_to_string(&skill).unwrap();
    assert_eq!(
        a.request("tools/call", json!({"name":"get_skill"}))["content"][0]["text"],
        initial
    );
    fs::write(&skill, "custom").unwrap();
    let mut other = Client::new(&dir, "other");
    assert_eq!(fs::read_to_string(&skill).unwrap(), "custom");
    assert_eq!(count.load(SeqCst), 0);
    let (x, y) = thread::scope(|s| {
        let thread = s.spawn(|| a.build("job"));
        let right = other.build("job");
        (thread.join().unwrap(), right)
    });
    let (win, wait) = if x["decision"] == "allow" {
        (&mut a, &mut other)
    } else {
        (&mut other, &mut a)
    };
    assert!(
        x["decision"] == "allow" && y["decision"] == "defer"
            || y["decision"] == "allow" && x["decision"] == "defer",
        "{x} {y}"
    );
    assert_eq!(count.load(SeqCst), 2);
    assert_eq!(
        win.invoke("release_resources", json!({"job":"job"}))["released"],
        true
    );
    mode.store(true, SeqCst);
    assert_eq!(wait.build("job")["reason"], "game");
    mode.store(false, SeqCst);
    assert_eq!(wait.build("job")["decision"], "allow");
    assert_eq!(count.load(SeqCst), 5);
    drop(server);
    assert_eq!(wait.build("after")["decision"], "defer");
    drop(a);
    drop(other);
    fs::remove_dir_all(dir).unwrap();
}
