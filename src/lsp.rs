//! Non-blocking JSON-RPC 2.0 client transport for language servers.
//!
//! The editor owns protocol policy; this module owns stdio framing and reader
//! threads.  No UI state is accessed by a reader thread.
use std::{collections::HashMap, ffi::OsString, io::{Read, Write}, path::PathBuf, process::{Child, ChildStdin, Command, Stdio}, sync::{mpsc::{self, Receiver, Sender}, Arc, Mutex}, thread};
use serde_json::Value;

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct ServerKey { pub root: PathBuf, pub language: String }

/// Converts an editor Unicode-scalar offset to the LSP default UTF-16 position.
pub fn utf16_position(text: &str, scalar_offset: usize) -> (usize, usize) {
    let mut line = 0; let mut character = 0;
    for character_value in text.chars().take(scalar_offset) {
        if character_value == '\n' { line += 1; character = 0; } else { character += character_value.len_utf16(); }
    }
    (line, character)
}

pub fn encode_message(value: &Value) -> Vec<u8> {
    let body = serde_json::to_vec(value).expect("JSON values serialize");
    let mut framed = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
    framed.extend(body); framed
}

/// Removes every complete LSP frame from `input`, retaining an incomplete tail.
pub fn decode_frames(input: &mut Vec<u8>) -> Result<Vec<Value>, String> {
    let mut output = Vec::new();
    while let Some(end) = input.windows(4).position(|bytes| bytes == b"\r\n\r\n").map(|at| at + 4) {
        let headers = std::str::from_utf8(&input[..end]).map_err(|_| "LSP headers are not UTF-8".to_owned())?;
        let length = headers.lines().find_map(|line| line.split_once(':').filter(|(name, _)| name.eq_ignore_ascii_case("content-length")).and_then(|(_, value)| value.trim().parse::<usize>().ok())).ok_or_else(|| "LSP message lacks Content-Length".to_owned())?;
        if input.len() < end + length { break; }
        let body = input[end..end + length].to_vec(); input.drain(..end + length);
        output.push(serde_json::from_slice(&body).map_err(|error| format!("invalid LSP JSON: {error}"))?);
    }
    Ok(output)
}

enum Event { Message(ServerKey, Value), Exited(ServerKey) }

struct Server { child: Child, stdin: Arc<Mutex<ChildStdin>>, initialized: bool, crashed_reported: bool }

/// Shared per-project/language server registry.  All methods are tick-safe:
/// `drain` uses only nonblocking channel and `try_wait` operations.
pub struct Manager { servers: HashMap<ServerKey, Server>, sender: Sender<Event>, receiver: Receiver<Event>, next_request_id: u64 }

impl Manager {
    pub fn new() -> Self { let (sender, receiver) = mpsc::channel(); Self { servers: HashMap::new(), sender, receiver, next_request_id: 1 } }
    pub fn has(&self, key: &ServerKey) -> bool { self.servers.contains_key(key) }
    pub fn initialized(&self, key: &ServerKey) -> bool { self.servers.get(key).is_some_and(|server| server.initialized) }
    pub fn set_initialized(&mut self, key: &ServerKey) { if let Some(server) = self.servers.get_mut(key) { server.initialized = true; } }
    pub fn start(&mut self, key: ServerKey, command: &[String], environment: &[(OsString, OsString)]) -> Result<(), String> {
        if self.has(&key) { return Ok(()); }
        let (program, arguments) = command.split_first().ok_or_else(|| "LSP server command is empty".to_owned())?;
        let mut child = Command::new(program); child.args(arguments).current_dir(&key.root).env_clear().envs(environment.iter().cloned()).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        let mut child = child.spawn().map_err(|error| format!("could not start LSP server {program}: {error}"))?;
        let stdin = Arc::new(Mutex::new(child.stdin.take().expect("stdin piped")));
        let stdout = child.stdout.take().expect("stdout piped"); let sender = self.sender.clone(); let reader_key = key.clone();
        thread::spawn(move || {
            let mut stdout = stdout; let mut pending = Vec::new(); let mut chunk = [0_u8; 4096];
            loop { match stdout.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(count) => { pending.extend_from_slice(&chunk[..count]); match decode_frames(&mut pending) { Ok(messages) => for message in messages { let _ = sender.send(Event::Message(reader_key.clone(), message)); }, Err(_) => break } }
            }}
            let _ = sender.send(Event::Exited(reader_key));
        });
        self.servers.insert(key, Server { child, stdin, initialized: false, crashed_reported: false }); Ok(())
    }
    pub fn request(&mut self, key: &ServerKey, method: &str, params: Value) -> Result<u64, String> { let id = self.next_request_id; self.next_request_id += 1; self.send(key, serde_json::json!({"jsonrpc":"2.0", "id":id, "method":method, "params":params}))?; Ok(id) }
    pub fn notify(&mut self, key: &ServerKey, method: &str, params: Value) -> Result<(), String> { self.send(key, serde_json::json!({"jsonrpc":"2.0", "method":method, "params":params})) }
    pub fn respond(&mut self, key: &ServerKey, id: Value, result: Value) -> Result<(), String> { self.send(key, serde_json::json!({"jsonrpc":"2.0", "id":id, "result":result})) }
    fn send(&mut self, key: &ServerKey, message: Value) -> Result<(), String> { let server = self.servers.get(key).ok_or_else(|| "LSP server is not running".to_owned())?; server.stdin.lock().map_err(|_| "LSP stdin lock poisoned".to_owned())?.write_all(&encode_message(&message)).map_err(|error| format!("could not write LSP message: {error}")) }
    pub fn drain(&mut self) -> Vec<(ServerKey, Value)> { let mut messages = Vec::new(); while let Ok(event) = self.receiver.try_recv() { match event { Event::Message(key, message) => messages.push((key, message)), Event::Exited(key) => if let Some(server) = self.servers.get_mut(&key) && !server.crashed_reported { server.crashed_reported = true; messages.push((key, serde_json::json!({"method":"$/omashu-emacs-crashed"}))); } } } for server in self.servers.values_mut() { let _ = server.child.try_wait(); } messages }
    pub fn shutdown(&mut self, key: &ServerKey) { let _ = self.request(key, "shutdown", Value::Null); }
    pub fn exit(&mut self, key: &ServerKey) { let _ = self.notify(key, "exit", Value::Null); }
    pub fn shutdown_all(&mut self) { let keys = self.servers.keys().cloned().collect::<Vec<_>>(); for key in &keys { self.shutdown(key); } }
    pub fn exit_all(&mut self) { let keys = self.servers.keys().cloned().collect::<Vec<_>>(); for key in &keys { self.exit(key); } }
}
impl Default for Manager { fn default() -> Self { Self::new() } }
impl Drop for Manager { fn drop(&mut self) { self.exit_all(); for server in self.servers.values_mut() { let _ = server.child.kill(); let _ = server.child.wait(); } } }
