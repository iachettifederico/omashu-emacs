//! Opt-in client for the real desktop test server.  Hyprland receives workspace 2
//! before spawning the editor, so this never opens a window on the active workspace.

use std::{fs::{File, Permissions}, io::{BufRead, BufReader, Write}, os::unix::{fs::PermissionsExt, net::UnixStream}, path::{Path, PathBuf}, process::Command, time::{Duration, Instant}};
use serde::Deserialize;

#[derive(Debug, Deserialize)] pub struct Window { pub buffer: String, pub point: usize }
#[derive(Debug, Deserialize)] pub struct Cursor { pub x: u32, pub y: u32 }
#[derive(Debug, Deserialize)] pub struct State { pub buffer: String, pub contents: String, pub point: usize, pub mark: Option<usize>, pub windows: Vec<Window>, pub echo_message: String, pub minibuffer_prompt: Option<String>, pub minibuffer_candidates: Vec<String>, pub window_width: u32, pub window_height: u32, pub cell_width: f32, pub cell_height: f32, pub cursor: Cursor }
pub struct Image { width: u32, height: u32 }
impl Image { pub fn width(&self) -> u32 { self.width } pub fn height(&self) -> u32 { self.height } }
pub struct Harness { socket: PathBuf, log: PathBuf, directory: tempfile::TempDir, pid: u32 }

impl Harness {
    pub fn launch(file: &Path) -> Result<Self, String> {
        let directory = tempfile::tempdir().map_err(|error| error.to_string())?;
        std::fs::set_permissions(directory.path(), Permissions::from_mode(0o700)).map_err(|error| error.to_string())?;
        let socket = directory.path().join("server.sock"); let pid_file = directory.path().join("my-emacs.pid");
        let binary = std::env::var("CARGO_BIN_EXE_my-emacs").map_err(|_| "cargo did not provide the my-emacs binary".to_owned())?;
        let log = directory.path().join("editor.log");
        let root = std::env::current_dir().map_err(|error| error.to_string())?;
        let command = format!("[workspace 2 silent] cd {} && devenv shell -- {binary} --test-server {} {} > {} 2>&1", shell_quote(&root), shell_quote(&socket), shell_quote(file), shell_quote(&log));
        let status = Command::new("hyprctl").args(["eval", &format!("hl.exec_cmd({command:?})")]).status().map_err(|error| format!("could not launch on Hyprland workspace 2: {error}"))?;
        if !status.success() { return Err(format!("Hyprland launch failed: {status}")); }
        let deadline = Instant::now() + Duration::from_secs(10);
        while !socket.exists() || !pid_file.exists() {
            if Instant::now() >= deadline { return Err(format!("editor did not create its test socket and PID file: {}", std::fs::read_to_string(&log).unwrap_or_default())); }
            std::thread::sleep(Duration::from_millis(20));
        }
        let pid = std::fs::read_to_string(&pid_file).map_err(|error| error.to_string())?.trim().parse().map_err(|error| format!("invalid editor PID: {error}"))?;
        Ok(Self { socket, log, directory, pid })
    }
    pub fn press(&mut self, keys: &str) -> Result<(), String> { self.request(serde_json::json!({"command":"keys","keys":keys.split_whitespace().collect::<Vec<_>>() })).map(|_| ()) }
    pub fn type_text(&mut self, text: &str) -> Result<(), String> { self.request(serde_json::json!({"command":"keys","keys":text.chars().map(|character| character.to_string()).collect::<Vec<_>>() })).map(|_| ()) }
    pub fn wait_idle(&mut self) -> Result<(), String> { self.request(serde_json::json!({"command":"wait_idle"})).map(|_| ()) }
    pub fn state(&mut self) -> Result<State, String> { serde_json::from_str(&self.request(serde_json::json!({"command":"state"}))?).map_err(|error| error.to_string()) }
    pub fn screenshot(&mut self, path: &Path) -> Result<(), String> { self.request(serde_json::json!({"command":"screenshot","path":path})).map(|_| ()) }
    pub fn screenshot_image(&self, path: &Path) -> Result<Image, String> { let decoder = png::Decoder::new(File::open(path).map_err(|error| error.to_string())?); let reader = decoder.read_info().map_err(|error| error.to_string())?; let info = reader.info(); Ok(Image { width: info.width, height: info.height }) }
    pub fn pixel(&self, path: &Path, x: u32, y: u32) -> Result<[u8; 4], String> { let decoder = png::Decoder::new(File::open(path).map_err(|error| error.to_string())?); let mut reader = decoder.read_info().map_err(|error| error.to_string())?; let mut pixels = vec![0; reader.output_buffer_size()]; let output = reader.next_frame(&mut pixels).map_err(|error| error.to_string())?; if x >= output.width || y >= output.height { return Err(format!("pixel ({x}, {y}) outside {}x{} image", output.width, output.height)); } let index = ((y * output.width + x) * 4) as usize; Ok(pixels[index..index + 4].try_into().unwrap()) }
    pub fn rectangle_has_non_background(&self, path: &Path, left: u32, top: u32, right: u32, bottom: u32, background: [u8; 4]) -> Result<bool, String> { let decoder = png::Decoder::new(File::open(path).map_err(|error| error.to_string())?); let mut reader = decoder.read_info().map_err(|error| error.to_string())?; let mut pixels = vec![0; reader.output_buffer_size()]; let output = reader.next_frame(&mut pixels).map_err(|error| error.to_string())?; if right > output.width || bottom > output.height { return Err(format!("rectangle ({left}, {top})..({right}, {bottom}) outside {}x{} image", output.width, output.height)); } Ok((top..bottom).any(|y| (left..right).any(|x| { let index = ((y * output.width + x) * 4) as usize; pixels[index..index + 4] != background }))) }
    fn request(&self, request: serde_json::Value) -> Result<String, String> { let mut stream = UnixStream::connect(&self.socket).map_err(|error| error.to_string())?; serde_json::to_writer(&mut stream, &request).map_err(|error| error.to_string())?; stream.write_all(b"\n").map_err(|error| error.to_string())?; let mut line = String::new(); BufReader::new(stream).read_line(&mut line).map_err(|error| error.to_string())?; if line.is_empty() { return Err(format!("test server closed the reply stream: {}", std::fs::read_to_string(&self.log).unwrap_or_default())); } let reply: serde_json::Value = serde_json::from_str(&line).map_err(|error| error.to_string())?; if reply["ok"] == true { reply["result"].as_str().map(str::to_owned).ok_or_else(|| "test server returned no result".into()) } else { Err(reply["error"].as_str().unwrap_or("test server rejected request").into()) } }
}
impl Drop for Harness { fn drop(&mut self) { let _ = Command::new("kill").args(["-TERM", &self.pid.to_string()]).status(); let _ = self.directory.path(); } }
fn shell_quote(path: &Path) -> String { format!("'{}'", path.display().to_string().replace('\'', "'\\''")) }
