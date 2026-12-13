//! System and test clipboard backends.

use std::{
    io::{Read, Write},
    process::{Command, Stdio},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

/// Text clipboard used by the editor. Implementations must return failures rather
/// than panicking so a clipboard outage cannot interrupt editing.
pub trait Clipboard: Send {
    fn get_text(&mut self) -> Result<String, String>;
    fn set_text(&mut self, text: &str) -> Result<(), String>;
    /// PRIMARY is independent from the ordinary clipboard on Wayland.
    fn get_primary_text(&mut self) -> Result<String, String> { Err("primary selection is unavailable".into()) }
    fn set_primary_text(&mut self, _text: &str) -> Result<(), String> { Err("primary selection is unavailable".into()) }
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

    // arboard's Wayland data-control backend exposes only the ordinary clipboard;
    // wl-clipboard is required for Wayland PRIMARY selection.
    fn get_primary_text(&mut self) -> Result<String, String> { wayland_get_primary_text() }
    fn set_primary_text(&mut self, text: &str) -> Result<(), String> { wayland_set_primary_text(text) }
}

const WAYLAND_TIMEOUT: Duration = Duration::from_millis(500);

/// Runs `wl-paste` while a reader drains stdout, preventing a pipe-buffer deadlock.
pub fn wayland_get_text() -> Result<String, String> {
    let mut child = Command::new("wl-paste").arg("--no-newline").stdout(Stdio::piped())
        .spawn().map_err(|error| format!("could not start wl-paste: {error}"))?;
    let stdout = child.stdout.take().ok_or_else(|| "wl-paste has no stdout".to_owned())?;
    let reader = thread::spawn(move || {
        let mut output = Vec::new();
        stdout.take(u64::MAX).read_to_end(&mut output).map(|_| output).map_err(|error| format!("could not read wl-paste: {error}"))
    });
    let status = wait_for(&mut child)?;
    let output = reader.join().map_err(|_| "wl-paste reader panicked".to_owned())??;
    if status.success() { String::from_utf8(output).map_err(|error| format!("wl-paste returned non-text: {error}")) }
    else { Err(format!("wl-paste exited with {status}")) }
}

/// Runs `wl-copy` while a writer supplies stdin, so its bounded process timeout applies even
/// when the command never consumes input.
pub fn wayland_set_text(text: &str) -> Result<(), String> {
    wayland_set_text_with_args(text, &[])
}

/// Reads the Wayland PRIMARY selection through wl-clipboard.
pub fn wayland_get_primary_text() -> Result<String, String> {
    let mut child = Command::new("wl-paste").args(["--primary", "--no-newline"]).stdout(Stdio::piped())
        .spawn().map_err(|error| format!("could not start wl-paste --primary: {error}"))?;
    let stdout = child.stdout.take().ok_or_else(|| "wl-paste --primary has no stdout".to_owned())?;
    let reader = thread::spawn(move || {
        let mut output = Vec::new();
        stdout.take(u64::MAX).read_to_end(&mut output).map(|_| output).map_err(|error| format!("could not read wl-paste --primary: {error}"))
    });
    let status = wait_for(&mut child)?;
    let output = reader.join().map_err(|_| "wl-paste --primary reader panicked".to_owned())??;
    if status.success() { String::from_utf8(output).map_err(|error| format!("wl-paste --primary returned non-text: {error}")) }
    else { Err(format!("wl-paste --primary exited with {status}")) }
}

/// Publishes the Wayland PRIMARY selection through wl-clipboard.
pub fn wayland_set_primary_text(text: &str) -> Result<(), String> {
    wayland_set_text_with_args(text, &["--primary"])
}

fn wayland_set_text_with_args(text: &str, args: &[&str]) -> Result<(), String> {
    // wl-copy forks a long-lived server that owns the selection; it must not inherit our stdout/stderr
    // (it would hold a launching terminal or test harness pipe open for as long as it serves).
    let mut child = Command::new("wl-copy").args(args).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()
        .map_err(|error| format!("could not start wl-copy: {error}"))?;
    let mut stdin = child.stdin.take().ok_or_else(|| "wl-copy has no stdin".to_owned())?;
    let bytes = text.as_bytes().to_vec();
    let writer = thread::spawn(move || stdin.write_all(&bytes).map_err(|error| format!("could not write wl-copy: {error}")));
    let status = wait_for(&mut child)?;
    let _ = writer.join().map_err(|_| "wl-copy writer panicked".to_owned())?;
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
    text: Arc<Mutex<Option<String>>>,
    primary: Arc<Mutex<Option<String>>>,
    primary_set_count: Arc<Mutex<usize>>,
}

impl InMemoryClipboard {
    pub fn new() -> Self { Self::default() }
    pub fn text(&self) -> Option<String> { self.text.lock().expect("in-memory clipboard lock").clone() }
    pub fn primary_text(&self) -> Option<String> { self.primary.lock().expect("in-memory primary lock").clone() }
    /// Number of editor PRIMARY writes, for deterministic debounce tests.
    pub fn primary_set_count(&self) -> usize { *self.primary_set_count.lock().expect("in-memory primary count lock") }
    pub fn set_primary_text(&self, text: &str) { *self.primary.lock().expect("in-memory primary lock") = Some(text.to_owned()); }
}

impl Clipboard for InMemoryClipboard {
    fn get_text(&mut self) -> Result<String, String> {
        self.text.lock().expect("in-memory clipboard lock").clone().ok_or_else(|| "clipboard is empty".into())
    }

    fn set_text(&mut self, text: &str) -> Result<(), String> {
        *self.text.lock().expect("in-memory clipboard lock") = Some(text.to_owned());
        Ok(())
    }

    fn get_primary_text(&mut self) -> Result<String, String> {
        self.primary.lock().expect("in-memory primary lock").clone().ok_or_else(|| "primary selection is empty".into())
    }

    fn set_primary_text(&mut self, text: &str) -> Result<(), String> {
        *self.primary.lock().expect("in-memory primary lock") = Some(text.to_owned());
        *self.primary_set_count.lock().expect("in-memory primary count lock") += 1;
        Ok(())
    }
}
