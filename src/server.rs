//! Private editor-server protocol.  Socket reader threads never touch [`Editor`];
//! the desktop event loop calls [`Server::drain`] on its main thread.

use std::{
    collections::{HashMap, VecDeque}, fs,
    io::{self, BufRead, BufReader, Read, Write},
    os::unix::{fs::{DirBuilderExt, FileTypeExt, MetadataExt}, net::{UnixListener, UnixStream}},
    path::{Path, PathBuf},
    sync::{atomic::{AtomicBool, AtomicUsize, Ordering}, mpsc::{self, Receiver, Sender}, Arc}, thread,
    time::Duration,
};
use serde::{Deserialize, Serialize};
use crate::editor::Editor;

const MAX_REQUEST_BYTES: usize = 1024 * 1024;
const MAX_CONNECTIONS: usize = 32;
const CLIENT_READ_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, Deserialize)]
#[serde(tag = "command", rename_all = "lowercase")]
enum Request {
    Open { file: PathBuf, line: Option<usize>, column: Option<usize>, #[serde(default)] wait: bool },
    Eval { code: String },
    Keys { keys: Vec<String> },
    #[serde(rename = "wait_idle")]
    WaitIdle,
    State,
    Screenshot { path: PathBuf },
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Reply { pub ok: bool, #[serde(skip_serializing_if = "Option::is_none")] pub result: Option<String>, #[serde(skip_serializing_if = "Option::is_none")] pub error: Option<String> }
impl Reply {
    pub fn ok(result: impl Into<String>) -> Self { Self { ok: true, result: Some(result.into()), error: None } }
    pub fn error(error: impl Into<String>) -> Self { Self { ok: false, result: None, error: Some(error.into()) } }
}
struct Pending { request: Request, reply: Sender<Reply> }

/// A test-only request, kept separate so normal server instances cannot accidentally
/// expose desktop automation.
pub enum TestRequest {
    Keys { keys: Vec<String>, reply: Sender<Reply> },
    WaitIdle { reply: Sender<Reply> },
    State { reply: Sender<Reply> },
    Screenshot { path: PathBuf, reply: Sender<Reply> },
}

pub struct Server {
    receiver: Receiver<Pending>, waiting: HashMap<PathBuf, Vec<Sender<Reply>>>, waiting_order: VecDeque<PathBuf>,
    test_requests: VecDeque<TestRequest>, test_enabled: bool, path: PathBuf, alive: Arc<AtomicBool>, listener: Option<thread::JoinHandle<()>>,
}
impl Server {
    pub fn start_in(directory: impl AsRef<Path>, wake: Arc<dyn Fn() + Send + Sync>) -> Result<Self, String> {
        let directory = directory.as_ref(); ensure_safe_directory(directory)?; Self::start_at(directory.join("server"), false, wake)
    }
    /// Starts the opt-in test endpoint at exactly `path`.  Its parent must be private.
    pub fn start_test_at(path: impl AsRef<Path>, wake: Arc<dyn Fn() + Send + Sync>) -> Result<Self, String> {
        let path = path.as_ref(); let parent = path.parent().ok_or_else(|| format!("test socket {} has no parent directory", path.display()))?;
        ensure_safe_directory(parent)?; Self::start_at(path.to_owned(), true, wake)
    }
    fn start_at(path: PathBuf, test_enabled: bool, wake: Arc<dyn Fn() + Send + Sync>) -> Result<Self, String> {
        let listener = bind_socket(&path)?; listener.set_nonblocking(true).map_err(|error| format!("could not configure {}: {error}", path.display()))?;
        let (sender, receiver) = mpsc::channel(); let alive = Arc::new(AtomicBool::new(true)); let thread_alive = Arc::clone(&alive);
        let handle = thread::spawn(move || {
            let connections = Arc::new(AtomicUsize::new(0));
            while thread_alive.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        if !try_acquire_connection(&connections) { let _ = write_reply(stream, &Reply::error("server is busy; too many concurrent connections")); continue; }
                        let sender = sender.clone(); let wake = Arc::clone(&wake); let connections = Arc::clone(&connections);
                        thread::spawn(move || { read_request(stream, sender, wake); connections.fetch_sub(1, Ordering::Release); });
                    },
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => thread::sleep(Duration::from_millis(10)), Err(_) => break,
                }
            }
        });
        Ok(Self { receiver, waiting: HashMap::new(), waiting_order: VecDeque::new(), test_requests: VecDeque::new(), test_enabled, path, alive, listener: Some(handle) })
    }
    pub fn start_default(wake: Arc<dyn Fn() + Send + Sync>) -> Result<Self, String> { Self::start_in(runtime_directory(), wake) }
    pub fn socket_path(&self) -> &Path { &self.path }
    pub fn take_test_requests(&mut self) -> Vec<TestRequest> { self.test_requests.drain(..).collect() }
    pub fn drain(&mut self, editor: &mut Editor) -> bool {
        let mut changed = false;
        while let Ok(pending) = self.receiver.try_recv() {
            changed = true;
            match pending.request {
                Request::Open { file, line, column, wait } => match editor.server_open(&file, line, column, wait) {
                    Ok(key) if wait => { if !self.waiting.contains_key(&key) { self.waiting_order.push_back(key.clone()); } self.waiting.entry(key).or_default().push(pending.reply); }
                    Ok(_) => { let _ = pending.reply.send(Reply::ok("")); } Err(error) => { let _ = pending.reply.send(Reply::error(error)); }
                },
                Request::Eval { code } => { let reply = editor.eval_result(&code, "<omashu-emacs-client>").map(Reply::ok).unwrap_or_else(|error| Reply::error(error.strip_prefix("RuntimeError: ").unwrap_or(&error))); let _ = pending.reply.send(reply); },
                Request::Keys { keys } => self.test_or_reject(TestRequest::Keys { keys, reply: pending.reply }),
                Request::WaitIdle => self.test_or_reject(TestRequest::WaitIdle { reply: pending.reply }),
                Request::State => self.test_or_reject(TestRequest::State { reply: pending.reply }),
                Request::Screenshot { path } => self.test_or_reject(TestRequest::Screenshot { path, reply: pending.reply }),
            }
        }
        if let Some(file) = editor.take_server_edit() { changed = true; if let Some(waiters) = self.waiting.remove(&file) { self.waiting_order.retain(|candidate| candidate != &file); for waiter in waiters { let _ = waiter.send(Reply::ok("")); } if let Some(next) = self.waiting_order.front() { let _ = editor.server_open(next, None, None, true); } } }
        changed
    }
    fn test_or_reject(&mut self, request: TestRequest) {
        if self.test_enabled { self.test_requests.push_back(request); } else { let reply = match request { TestRequest::Keys { reply, .. } | TestRequest::WaitIdle { reply } | TestRequest::State { reply } | TestRequest::Screenshot { reply, .. } => reply }; let _ = reply.send(Reply::error("test requests require --test-server")); }
    }
}
impl Drop for Server { fn drop(&mut self) { self.alive.store(false, Ordering::Relaxed); let _ = UnixStream::connect(&self.path); if let Some(handle) = self.listener.take() { let _ = handle.join(); } let _ = fs::remove_file(&self.path); } }

fn try_acquire_connection(connections: &AtomicUsize) -> bool {
    let mut current = connections.load(Ordering::Acquire);
    loop {
        if current >= MAX_CONNECTIONS { return false; }
        match connections.compare_exchange_weak(current, current + 1, Ordering::AcqRel, Ordering::Acquire) { Ok(_) => return true, Err(actual) => current = actual }
    }
}
fn read_request(stream: UnixStream, sender: Sender<Pending>, wake: Arc<dyn Fn() + Send + Sync>) {
    let _ = stream.set_read_timeout(Some(CLIENT_READ_TIMEOUT));
    let mut reader = BufReader::new(stream); let response = read_bounded_line(&mut reader, MAX_REQUEST_BYTES, "server request").and_then(|line| serde_json::from_str::<Request>(&line).map_err(|error| format!("invalid server request: {error}")));
    let stream = reader.into_inner(); match response { Ok(request) => { let (reply, response) = mpsc::channel(); if sender.send(Pending { request, reply }).is_ok() { wake(); if let Ok(reply) = response.recv() { let _ = write_reply(stream, &reply); } } }, Err(error) => { let _ = write_reply(stream, &Reply::error(error)); } }
}
fn read_bounded_line(reader: &mut BufReader<UnixStream>, maximum: usize, description: &str) -> Result<String, String> {
    let mut bytes = Vec::new(); reader.by_ref().take((maximum + 1) as u64).read_until(b'\n', &mut bytes).map_err(|error| format!("could not read {description}: {error}"))?;
    if bytes.is_empty() { return Err(format!("invalid {description}: empty request")); }
    if bytes.len() > maximum { return Err(format!("{description} is too large (maximum {maximum} bytes)")); }
    String::from_utf8(bytes).map_err(|error| format!("invalid {description}: {error}"))
}
fn write_reply(mut stream: UnixStream, reply: &Reply) -> io::Result<()> { serde_json::to_writer(&mut stream, reply).map_err(io::Error::other)?; stream.write_all(b"\n") }
fn bind_socket(path: &Path) -> Result<UnixListener, String> {
    match UnixListener::bind(path) {
        Ok(listener) => Ok(listener),
        Err(_) => {
            let metadata = fs::symlink_metadata(path).map_err(|error| format!("could not inspect existing socket {}: {error}", path.display()))?;
            if !metadata.file_type().is_socket() { return Err(format!("refusing to replace non-socket path {}", path.display())); }
            let uid = current_uid()?;
            if metadata.uid() != uid { return Err(format!("refusing to replace socket {} owned by another user", path.display())); }
            match UnixStream::connect(path) {
                Ok(_) => Err(format!("a omashu-emacs server is already running at {}", path.display())),
                Err(error) if error.kind() == io::ErrorKind::ConnectionRefused => { fs::remove_file(path).map_err(|remove| format!("could not remove stale socket {}: {remove}", path.display()))?; UnixListener::bind(path).map_err(|bind| format!("could not listen on {}: {bind}", path.display())) },
                Err(error) => Err(format!("could not connect to existing socket {}: {error}", path.display())),
            }
        },
    }
}
pub fn ensure_safe_directory(directory: &Path) -> Result<(), String> {
    match fs::symlink_metadata(directory) {
        Ok(_) => {},
        Err(error) if error.kind() == io::ErrorKind::NotFound => create_private_directory(directory)?,
        Err(error) => return Err(format!("could not inspect runtime directory {}: {error}", directory.display())),
    }
    let metadata = fs::symlink_metadata(directory).map_err(|error| format!("could not inspect runtime directory {}: {error}", directory.display()))?;
    if metadata.file_type().is_symlink() { return Err(format!("runtime path {} is a symlink", directory.display())); }
    if !metadata.is_dir() { return Err(format!("runtime path {} is not a directory", directory.display())); }
    if metadata.uid() != current_uid()? { return Err(format!("runtime directory {} is owned by another user", directory.display())); }
    if metadata.mode() & 0o077 != 0 { return Err(format!("runtime directory {} is accessible by group or others", directory.display())); }
    Ok(())
}
fn create_private_directory(directory: &Path) -> Result<(), String> {
    if let Some(parent) = directory.parent()
        && matches!(fs::symlink_metadata(parent), Err(error) if error.kind() == io::ErrorKind::NotFound) { create_private_directory(parent)?; }
    match fs::DirBuilder::new().mode(0o700).create(directory) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        Err(error) => Err(format!("could not create runtime directory {}: {error}", directory.display())),
    }
}
fn current_uid() -> Result<u32, String> { fs::metadata("/proc/self").map(|metadata| metadata.uid()).map_err(|error| format!("could not determine current user: {error}")) }
pub fn runtime_directory() -> PathBuf { std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).map(|path| path.join("omashu-emacs")).unwrap_or_else(|| PathBuf::from(format!("/tmp/omashu-emacs-{}", fs::metadata("/proc/self").map(|meta| meta.uid()).unwrap_or(0)))) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn normal_server_refuses_test_requests() { let temp = tempfile::tempdir().unwrap(); let mut server = Server::start_in(temp.path().join("runtime"), Arc::new(|| {})).unwrap(); let (sender, receiver) = mpsc::channel(); server.test_or_reject(TestRequest::State { reply: sender }); assert_eq!(receiver.recv().unwrap(), Reply::error("test requests require --test-server")); }
}
