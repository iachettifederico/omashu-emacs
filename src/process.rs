//! Small asynchronous child-process facility.
//!
//! Construction only creates a channel.  Commands explicitly call [`ProcessManager::spawn`];
//! stdout is drained by a reader thread before the child is reaped, avoiding pipe deadlocks.

use std::{
    collections::HashMap,
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
    sync::{mpsc::{self, Receiver, Sender}, Arc},
    thread,
};

pub type ProcessId = u64;

#[derive(Debug, Clone)]
pub struct ProcessOutput {
    pub id: ProcessId,
    pub generation: u64,
    pub line: String,
}

enum Event {
    Line(ProcessOutput),
    /// The reader reached end of output (the child is reaped separately with try_wait).
    Finished,
}

/// Owns explicitly spawned children and their stdout readers.
pub struct ProcessManager {
    next_id: ProcessId,
    children: HashMap<ProcessId, Child>,
    sender: Sender<Event>,
    receiver: Receiver<Event>,
    wake: Option<Arc<dyn Fn() + Send + Sync>>,
}

impl ProcessManager {
    /// Does not start processes or access OS resources.
    pub fn new() -> Self {
        let (sender, receiver) = mpsc::channel();
        Self { next_id: 1, children: HashMap::new(), sender, receiver, wake: None }
    }

    /// Sets an optional front-end wakeup invoked by the stdout reader.
    pub fn set_wake(&mut self, wake: Option<Arc<dyn Fn() + Send + Sync>>) { self.wake = wake; }

    /// Starts a child. Its stdout is consumed on a dedicated thread immediately.
    pub fn spawn(&mut self, command: &mut Command, generation: u64) -> Result<ProcessId, String> {
        command.stdout(Stdio::piped()).stderr(Stdio::null());
        let mut child = command.spawn().map_err(|error| {
            let program = command.get_program().to_string_lossy().into_owned();
            if error.kind() == std::io::ErrorKind::NotFound {
                // Emacs's make-process wording when the program is not on PATH.
                format!("Searching for program: No such file or directory, {program}")
            } else {
                format!("could not start {program}: {error}")
            }
        })?;
        let stdout = child.stdout.take().expect("stdout was piped");
        let id = self.next_id;
        self.next_id += 1;
        let sender = self.sender.clone();
        let wake = self.wake.clone();
        thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            let mut bytes = Vec::new();
            loop {
                bytes.clear();
                match reader.read_until(b'\n', &mut bytes) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        if bytes.last() == Some(&b'\n') { bytes.pop(); }
                        if bytes.last() == Some(&b'\r') { bytes.pop(); }
                        let line = String::from_utf8_lossy(&bytes).into_owned();
                        let _ = sender.send(Event::Line(ProcessOutput { id, generation, line }));
                        if let Some(wake) = &wake { wake(); }
                    }
                }
            }
            let _ = sender.send(Event::Finished);
            if let Some(wake) = &wake { wake(); }
        });
        self.children.insert(id, child);
        Ok(id)
    }

    /// Drains ready output without waiting. A finished child is reaped after its reader EOF.
    pub fn drain(&mut self, mut on_line: impl FnMut(ProcessOutput)) -> bool {
        let mut changed = false;
        while let Ok(event) = self.receiver.try_recv() {
            changed = true;
            match event {
                Event::Line(output) => on_line(output),
                Event::Finished => {}
            }
        }
        // EOF on stdout does not mean the child exited: it may keep running with stdout
        // closed. Reap only children whose status is already available.
        let exited = self.children.iter_mut().filter_map(|(&id, child)| child.try_wait().ok().flatten().map(|_| id)).collect::<Vec<_>>();
        for id in exited { self.children.remove(&id); changed = true; }
        changed
    }

    pub fn kill(&mut self, id: ProcessId) {
        if let Some(mut child) = self.children.remove(&id) {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    pub fn kill_all(&mut self) {
        for (_, mut child) in self.children.drain() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    pub fn live_count(&self) -> usize { self.children.len() }
}

impl Default for ProcessManager { fn default() -> Self { Self::new() } }
impl Drop for ProcessManager { fn drop(&mut self) { self.kill_all(); } }
