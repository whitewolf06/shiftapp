use std::{
    fs,
    io::{BufRead, BufReader, Read},
    net::{Ipv4Addr, SocketAddr, TcpStream},
    os::windows::{io::AsRawHandle, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use windows::Win32::{
    Foundation::{FILETIME, HANDLE},
    System::Threading::{CREATE_NO_WINDOW, GetProcessTimes},
};

const SERVER: &str = r#"
setTimeout(() => process.exit(1), 45000);
process.stdin.on('end', () => process.exit(0)).resume();
const server = require('net').createServer(socket => socket.write('!'));
server.listen(0, '127.0.0.1', () => console.log(server.address().port));
"#;

struct Project(PathBuf);

impl Project {
    fn create() -> Self {
        let target = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .unwrap()
            .join("target");
        let trees = target.join("forgotten-tests/.codex/worktrees");
        fs::create_dir_all(&trees).unwrap();
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = trees.join(format!("{}-{nonce}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let project = Self(dir.join("Project"));
        fs::create_dir(&project.0).unwrap();
        fs::create_dir(project.0.join(".git")).unwrap();
        fs::write(
            project.0.join("package.json"),
            r#"{"name":"project","private":true}"#,
        )
        .unwrap();
        project
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        // Only remove the known fixture files and the newly created empty directories.
        let _ = fs::remove_file(self.0.join("package.json"));
        let _ = fs::remove_dir(self.0.join(".git"));
        let _ = fs::remove_dir(&self.0);
        let _ = fs::remove_dir(self.0.parent().unwrap());
    }
}

struct Server(Child);

impl Server {
    fn start(project: &Project) -> Self {
        Self(
            Command::new("node.exe")
                .args(["-e", SERVER])
                .env_remove("NODE_OPTIONS")
                .env_remove("NODE_PATH")
                .current_dir(&project.0)
                .creation_flags(CREATE_NO_WINDOW.0)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .expect("need node.exe on PATH for the local listener test"),
        )
    }

    fn creation(&self) -> u64 {
        let mut times = [FILETIME::default(); 4];
        let [start, exit, kernel, user] = &mut times;
        // SAFETY: Child retains the process handle and all four outputs are disjoint.
        unsafe {
            GetProcessTimes(HANDLE(self.0.as_raw_handle()), start, exit, kernel, user).unwrap();
        }
        (u64::from(start.dwHighDateTime) << 32) | u64::from(start.dwLowDateTime)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        drop(self.0.stdin.take());
        for _ in 0..50 {
            if let Ok(Some(_)) = self.0.try_wait() {
                return;
            }
            thread::sleep(Duration::from_millis(20));
        }
        // Fallback uses our original child handle only, never a PID from the scanner.
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn worktree_listener_is_excluded_while_serving_a_client() {
    let project = Project::create();
    let mut server = Server::start(&project);
    let mut line = String::new();
    BufReader::new(server.0.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let port: u16 = line.trim().parse().expect("listener port");
    let pid = server.0.id();
    let creation = server.creation();
    let ours = |item: &super::Finding| item.pid == pid && item.creation == creation;

    let entries = super::scan_with_min_age(0).unwrap();
    let mut matches = entries.iter().filter(|item| ours(item));
    let item = matches.next().expect("missing idle Node listener");
    assert!(matches.next().is_none());
    assert!(item.agent_worktree && !item.orphan);
    assert!(item.ports.contains(&port));
    assert!(!item.project.is_empty());
    assert_eq!(
        item.root.as_ref().unwrap().canonicalize().unwrap(),
        project.0.canonicalize().unwrap()
    );
    assert!(item.private_bytes.is_some_and(|value| value > 0));
    assert!(!super::scan().unwrap().iter().any(ours));

    assert!(server.0.try_wait().unwrap().is_none());
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let timeout = Duration::from_secs(3);
    let mut stream = TcpStream::connect_timeout(&addr, timeout).unwrap();
    stream.set_read_timeout(Some(timeout)).unwrap();
    let mut ack = [0; 1];
    stream.read_exact(&mut ack).unwrap();
    assert_eq!(&ack, b"!");
    crate::approval::tests::rejects_late_client(item);
    assert!(!super::scan_with_min_age(0).unwrap().iter().any(ours));
    assert!(server.0.try_wait().unwrap().is_none());
    drop(stream);
}
