//! One local-only Windows pipe instance. Clients share the running tray's in-memory budget.
use super::Packet;
use serde_json::{Value, json};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::windows::{
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle},
    },
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, HANDLE},
        Storage::FileSystem::{
            FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX, SECURITY_IDENTIFICATION,
        },
        System::Pipes::*,
    },
    core::{GUID, HSTRING},
};

const LIMIT: usize = 4096;
const ENDPOINT: &str = "agent-channel.json";

pub fn identifier() -> io::Result<String> {
    GUID::new()
        .map(|g| format!("{:032x}", g.to_u128()))
        .map_err(io::Error::other)
}

fn path(id: &str) -> io::Result<String> {
    if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(io::Error::other("invalid endpoint"));
    }
    Ok(format!(r"\\.\pipe\ShiftApp-{id}"))
}

fn connect(path: &str) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .security_qos_flags(SECURITY_IDENTIFICATION.0)
        .open(path)
}

pub fn call(dir: &Path, packet: &Packet) -> io::Result<Value> {
    let mut info = String::new();
    File::open(dir.join(ENDPOINT))?
        .take(128)
        .read_to_string(&mut info)?;
    let name = path(&serde_json::from_str::<String>(&info)?)?;
    let start = Instant::now();
    let mut pipe = loop {
        match connect(&name) {
            Err(e)
                if e.raw_os_error() == Some(ERROR_PIPE_BUSY.0 as i32)
                    && start.elapsed() < Duration::from_secs(4) =>
            {
                thread::sleep(Duration::from_millis(15))
            }
            result => break result?,
        }
    };
    send(&mut pipe, &serde_json::to_vec(packet)?)?;
    let data = read_message(&mut pipe, Duration::from_secs(4))?;
    Ok(serde_json::from_slice(&data)?)
}

fn send(file: &mut File, data: &[u8]) -> io::Result<()> {
    if data.len() > LIMIT || file.write(data)? != data.len() {
        return Err(io::Error::other("invalid frame"));
    }
    Ok(())
}

fn pending(file: &File) -> io::Result<usize> {
    let mut size = 0;
    // SAFETY: file owns this pipe handle; the only output is a writable u32.
    unsafe {
        PeekNamedPipe(
            HANDLE(file.as_raw_handle()),
            None,
            0,
            None,
            Some(&mut size),
            None,
        )
    }?;
    Ok(size as usize)
}

fn read_message(file: &mut File, limit: Duration) -> io::Result<Vec<u8>> {
    let start = Instant::now();
    loop {
        let size = pending(file)?;
        if size > LIMIT {
            return Err(io::Error::other("frame too large"));
        }
        if size > 0 {
            let mut data = vec![0; size];
            file.read_exact(&mut data)?;
            return Ok(data);
        }
        if start.elapsed() > limit {
            return Err(io::ErrorKind::TimedOut.into());
        }
        thread::sleep(Duration::from_millis(4));
    }
}

pub struct Server {
    name: String,
    channel: PathBuf,
    stop: Arc<AtomicBool>,
}
impl Server {
    pub fn start(
        dir: &Path,
        mut process: impl FnMut(Packet) -> Value + Send + 'static,
    ) -> io::Result<Self> {
        let id = identifier()?;
        let name = path(&id)?;
        // SAFETY: local, unique, non-inheritable pipe. Exactly one file owns the handle.
        let handle = unsafe {
            CreateNamedPipeW(
                &HSTRING::from(&name),
                PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
                PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                LIMIT as u32,
                LIMIT as u32,
                500,
                None,
            )
        };
        if handle.is_invalid() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: CreateNamedPipeW succeeded, and ownership is transferred exactly once.
        let mut pipe = unsafe { File::from_raw_handle(handle.0) };
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        thread::Builder::new()
            .name("agent-pipe".into())
            .spawn(move || {
                let raw = HANDLE(pipe.as_raw_handle());
                while !flag.load(Ordering::Acquire) {
                    // SAFETY: synchronous server pipe remains open throughout this loop.
                    if let Err(e) = unsafe { ConnectNamedPipe(raw, None) }
                        && e.code() != ERROR_PIPE_CONNECTED.to_hresult()
                    {
                        // A client can disconnect before ConnectNamedPipe runs.
                        // SAFETY: same live handle, exclusively owned by this server thread.
                        if unsafe { DisconnectNamedPipe(raw) }.is_err() {
                            break;
                        }
                        continue;
                    }
                    if flag.load(Ordering::Acquire) {
                        break;
                    }
                    if let Ok(input) = read_message(&mut pipe, Duration::from_millis(600)) {
                        let reply = match serde_json::from_slice(&input) {
                            Ok(packet) => process(packet),
                            Err(_) => json!({"error":"invalid_request"}),
                        };
                        if send(&mut pipe, reply.to_string().as_bytes()).is_ok() {
                            // Wait for a reader to close, but never block indefinitely on a dead client.
                            let deadline = Instant::now() + Duration::from_millis(500);
                            while Instant::now() < deadline && pending(&pipe).is_ok() {
                                thread::sleep(Duration::from_millis(4))
                            }
                        }
                    }
                    // SAFETY: the thread still owns the synchronous server handle.
                    let _ = unsafe { DisconnectNamedPipe(raw) };
                }
            })?;
        let server = Self {
            name,
            channel: dir.join(ENDPOINT),
            stop,
        };
        let tmp = dir.join(format!("agent-{id}.tmp"));
        fs::write(&tmp, serde_json::to_vec(&id)?)?;
        if let Err(e) = fs::rename(&tmp, &server.channel) {
            let _ = fs::remove_file(tmp);
            return Err(e);
        }
        Ok(server)
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        let _ = fs::remove_file(&self.channel);
        // Wake the idle blocking listener without a background timer.
        let _ = connect(&self.name);
    }
}
