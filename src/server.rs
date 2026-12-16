//! Private editor-server protocol.
//!
//! The socket transports one newline-delimited JSON request per connection. Requests are
//! `{"command":"open","file":PATH,"line":N,"column":N,"wait":BOOL}` and
//! `{"command":"eval","code":RUBY}`. Replies are
//! `{"ok":BOOL,"result":STRING?,"error":STRING?}`. Socket reader threads never
//! touch [`Editor`]; the desktop event loop calls [`Server::drain`] on its main thread.

use std::{
    collections::{HashMap, VecDeque},
    fs,
    io::{self, BufRead, BufReader, Write},
    os::unix::{fs::{MetadataExt, PermissionsExt}, net::{UnixListener, UnixStream}},
    path::{Path, PathBuf},
    sync::{atomic::{AtomicBool, Ordering}, mpsc::{self, Receiver, Sender}, Arc},
    thread,
    time::Duration,
};

use serde::{Deserialize, Serialize};

use crate::editor::Editor;

#[derive(Debug, Deserialize)]
#[serde(tag = "command", rename_all = "lowercase")]
enum Request {
    Open { file: PathBuf, line: Option<usize>, column: Option<usize>, #[serde(default)] wait: bool },
    Eval { code: String },
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Reply {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl Reply {
    fn ok(result: impl Into<String>) -> Self { Self { ok: true, result: Some(result.into()), error: None } }
    fn error(error: impl Into<String>) -> Self { Self { ok: false, result: None, error: Some(error.into()) } }
}

struct Pending { request: Request, reply: Sender<Reply> }

/// The editor-owned end of a private Unix-domain server.
pub struct Server {
    receiver: Receiver<Pending>,
    waiting: HashMap<PathBuf, Vec<Sender<Reply>>>,
    /// First-come order lets C-x # select the next waiting buffer.
    waiting_order: VecDeque<PathBuf>,
    path: PathBuf,
    alive: Arc<AtomicBool>,
    listener: Option<thread::JoinHandle<()>>,
}

impl Server {
    /// Starts a server in an explicitly supplied, already-private runtime directory.
    /// This is public for headless tests; only `main.rs` calls [`Self::start_default`].
    pub fn start_in(directory: impl AsRef<Path>, wake: Arc<dyn Fn() + Send + Sync>) -> Result<Self, String> {
        let directory = directory.as_ref();
        ensure_safe_directory(directory)?;
        let path = directory.join("server");
        let listener = bind_socket(&path)?;
        listener.set_nonblocking(true).map_err(|error| format!("could not configure {}: {error}", path.display()))?;
        let (sender, receiver) = mpsc::channel();
        let alive = Arc::new(AtomicBool::new(true));
        let thread_alive = Arc::clone(&alive);
        let handle = thread::spawn(move || {
            while thread_alive.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let sender = sender.clone();
                        let wake = Arc::clone(&wake);
                        thread::spawn(move || read_request(stream, sender, wake));
                    }
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => thread::sleep(Duration::from_millis(10)),
                    Err(_) => break,
                }
            }
        });
        Ok(Self { receiver, waiting: HashMap::new(), waiting_order: VecDeque::new(), path, alive, listener: Some(handle) })
    }

    /// Uses `$XDG_RUNTIME_DIR/my-emacs`, falling back to `/tmp/my-emacs-<uid>`.
    pub fn start_default(wake: Arc<dyn Fn() + Send + Sync>) -> Result<Self, String> {
        let directory = runtime_directory();
        Self::start_in(directory, wake)
    }

    pub fn socket_path(&self) -> &Path { &self.path }

    /// Executes queued work on the editor thread and sends any ready replies.
    pub fn drain(&mut self, editor: &mut Editor) -> bool {
        let mut changed = false;
        while let Ok(pending) = self.receiver.try_recv() {
            changed = true;
            match pending.request {
                Request::Open { file, line, column, wait } => match editor.server_open(&file, line, column, wait) {
                    Ok(key) if wait => {
                        if !self.waiting.contains_key(&key) { self.waiting_order.push_back(key.clone()); }
                        self.waiting.entry(key).or_default().push(pending.reply);
                    }
                    Ok(_) => { let _ = pending.reply.send(Reply::ok("")); }
                    Err(error) => { let _ = pending.reply.send(Reply::error(error)); }
                },
                Request::Eval { code } => {
                    let reply = match editor.eval_result(&code, "<my-emacs-client>") {
                        Ok(value) => Reply::ok(value),
                        // emacsclient presents the exception's message, not mruby's
                        // RuntimeError class prefix.
                        Err(error) => Reply::error(error.strip_prefix("RuntimeError: ").unwrap_or(&error)),
                    };
                    let _ = pending.reply.send(reply);
                }
            }
        }
        if let Some(file) = editor.take_server_edit() {
            changed = true;
            if let Some(waiters) = self.waiting.remove(&file) {
                self.waiting_order.retain(|candidate| candidate != &file);
                for waiter in waiters { let _ = waiter.send(Reply::ok("")); }
                if let Some(next) = self.waiting_order.front() {
                    // `server_open` selects an already-open buffer without reopening it.
                    let _ = editor.server_open(next, None, None, true);
                }
            }
        }
        changed
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.alive.store(false, Ordering::Relaxed);
        // A connection wakes a listener sleeping in accept's retry loop; the thread owns its listener.
        let _ = UnixStream::connect(&self.path);
        if let Some(handle) = self.listener.take() { let _ = handle.join(); }
        let _ = fs::remove_file(&self.path);
    }
}

fn read_request(stream: UnixStream, sender: Sender<Pending>, wake: Arc<dyn Fn() + Send + Sync>) {
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    let response = match reader.read_line(&mut line) {
        Ok(0) => return,
        Ok(_) => serde_json::from_str::<Request>(&line).map_err(|error| format!("invalid server request: {error}")),
        Err(error) => Err(format!("could not read server request: {error}")),
    };
    let stream = reader.into_inner();
    match response {
        Ok(request) => {
            let (reply, response) = mpsc::channel();
            if sender.send(Pending { request, reply }).is_ok() {
                wake();
                if let Ok(reply) = response.recv() { let _ = write_reply(stream, &reply); }
            }
        }
        Err(error) => { let _ = write_reply(stream, &Reply::error(error)); }
    }
}

fn write_reply(mut stream: UnixStream, reply: &Reply) -> io::Result<()> {
    serde_json::to_writer(&mut stream, reply).map_err(io::Error::other)?;
    stream.write_all(b"\n")
}

fn bind_socket(path: &Path) -> Result<UnixListener, String> {
    match UnixListener::bind(path) {
        Ok(listener) => Ok(listener),
        Err(_error) if path.exists() => match UnixStream::connect(path) {
            Ok(_) => Err(format!("a my-emacs server is already running at {}", path.display())),
            // A filesystem socket remains after its listener exits.  Only an
            // actual refused connection proves this one is stale; other I/O
            // failures must not let a new server steal an unknown endpoint.
            Err(error) if error.kind() == io::ErrorKind::ConnectionRefused => {
                fs::remove_file(path).map_err(|remove| format!("could not remove stale socket {}: {remove}", path.display()))?;
                UnixListener::bind(path).map_err(|bind| format!("could not listen on {}: {bind}", path.display()))
            }
            Err(error) => Err(format!("could not connect to existing socket {}: {error}", path.display())),
        },
        Err(error) => Err(format!("could not listen on {}: {error}", path.display())),
    }
}

/// Creates the directory at mode 0700 and rejects unsafe existing directories.
pub fn ensure_safe_directory(directory: &Path) -> Result<(), String> {
    if !directory.exists() {
        fs::create_dir_all(directory).map_err(|error| format!("could not create runtime directory {}: {error}", directory.display()))?;
        fs::set_permissions(directory, fs::Permissions::from_mode(0o700)).map_err(|error| format!("could not protect runtime directory {}: {error}", directory.display()))?;
    }
    let metadata = fs::metadata(directory).map_err(|error| format!("could not inspect runtime directory {}: {error}", directory.display()))?;
    if !metadata.is_dir() { return Err(format!("runtime path {} is not a directory", directory.display())); }
    let uid = fs::metadata("/proc/self").map_err(|error| format!("could not determine current user: {error}"))?.uid();
    if metadata.uid() != uid { return Err(format!("runtime directory {} is owned by another user", directory.display())); }
    if metadata.mode() & 0o077 != 0 { return Err(format!("runtime directory {} is accessible by group or others", directory.display())); }
    Ok(())
}

pub fn runtime_directory() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).map(|path| path.join("my-emacs"))
        .unwrap_or_else(|| PathBuf::from(format!("/tmp/my-emacs-{}", fs::metadata("/proc/self").map(|meta| meta.uid()).unwrap_or(0))))
}
