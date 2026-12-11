//! System and test clipboard backends.

use std::{
    cell::RefCell,
    io::{Read, Write},
    process::{Command, Stdio},
    rc::Rc,
    thread,
    time::{Duration, Instant},
};

/// Text clipboard used by the editor. Implementations must return failures rather
/// than panicking so a clipboard outage cannot interrupt editing.
pub trait Clipboard {
    fn get_text(&mut self) -> Result<String, String>;
    fn set_text(&mut self, text: &str) -> Result<(), String>;
}

enum SystemBackend {
    Arboard(arboard::Clipboard),
    WaylandCommands,
}

/// The system clipboard. It prefers arboard's Wayland data-control backend and
/// falls back to `wl-copy`/`wl-paste` if that backend is unavailable or errors.
pub struct SystemClipboard {
    backend: SystemBackend,
}

impl SystemClipboard {
    pub fn new() -> Self {
        let backend = arboard::Clipboard::new().map(SystemBackend::Arboard)
            .unwrap_or(SystemBackend::WaylandCommands);
        Self { backend }
    }

    fn fallback(&mut self) { self.backend = SystemBackend::WaylandCommands; }
}

impl Default for SystemClipboard {
    fn default() -> Self { Self::new() }
}

impl Clipboard for SystemClipboard {
    fn get_text(&mut self) -> Result<String, String> {
        match &mut self.backend {
            SystemBackend::Arboard(clipboard) => match clipboard.get_text() {
                Ok(text) => Ok(text),
                Err(_) => { self.fallback(); wayland_get_text() }
            },
            SystemBackend::WaylandCommands => wayland_get_text(),
        }
    }

    fn set_text(&mut self, text: &str) -> Result<(), String> {
        match &mut self.backend {
            SystemBackend::Arboard(clipboard) => match clipboard.set_text(text) {
                Ok(()) => Ok(()),
                Err(_) => { self.fallback(); wayland_set_text(text) }
            },
            SystemBackend::WaylandCommands => wayland_set_text(text),
        }
    }
}

const WAYLAND_TIMEOUT: Duration = Duration::from_millis(500);

fn wayland_get_text() -> Result<String, String> {
    let mut child = Command::new("wl-paste").arg("--no-newline").stdout(Stdio::piped())
        .spawn().map_err(|error| format!("could not start wl-paste: {error}"))?;
    let status = wait_for(&mut child)?;
    let mut output = Vec::new();
    child.stdout.take().ok_or_else(|| "wl-paste has no stdout".to_owned())?.read_to_end(&mut output)
        .map_err(|error| format!("could not read wl-paste: {error}"))?;
    if status.success() { String::from_utf8(output).map_err(|error| format!("wl-paste returned non-text: {error}")) }
    else { Err(format!("wl-paste exited with {status}")) }
}

fn wayland_set_text(text: &str) -> Result<(), String> {
    let mut child = Command::new("wl-copy").stdin(Stdio::piped()).spawn()
        .map_err(|error| format!("could not start wl-copy: {error}"))?;
    child.stdin.take().ok_or_else(|| "wl-copy has no stdin".to_owned())?.write_all(text.as_bytes())
        .map_err(|error| format!("could not write wl-copy: {error}"))?;
    let status = wait_for(&mut child)?;
    if status.success() { Ok(()) } else { Err(format!("wl-copy exited with {status}")) }
}

fn wait_for(child: &mut std::process::Child) -> Result<std::process::ExitStatus, String> {
    let deadline = Instant::now() + WAYLAND_TIMEOUT;
    loop {
        if let Some(status) = child.try_wait().map_err(|error| format!("clipboard process status: {error}"))? { return Ok(status); }
        if Instant::now() >= deadline {
            child.kill().map_err(|error| format!("could not stop timed out clipboard process: {error}"))?;
            let _ = child.wait();
            return Err("clipboard command timed out".into());
        }
        thread::sleep(Duration::from_millis(10));
    }
}

/// Shared in-memory clipboard for deterministic tests and embedders.
#[derive(Clone, Default)]
pub struct InMemoryClipboard {
    text: Rc<RefCell<Option<String>>>,
}

impl InMemoryClipboard {
    pub fn new() -> Self { Self::default() }
    pub fn text(&self) -> Option<String> { self.text.borrow().clone() }
}

impl Clipboard for InMemoryClipboard {
    fn get_text(&mut self) -> Result<String, String> {
        self.text.borrow().clone().ok_or_else(|| "clipboard is empty".into())
    }

    fn set_text(&mut self, text: &str) -> Result<(), String> {
        *self.text.borrow_mut() = Some(text.to_owned());
        Ok(())
    }
}
