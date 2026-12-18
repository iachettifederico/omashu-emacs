//! Small asynchronous child-process facility.
//!
//! Construction only creates a channel.  Commands explicitly call [`ProcessManager::spawn`];
//! stdout is drained by a reader thread before the child is reaped, avoiding pipe deadlocks.

use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Read, Write},
    process::{Child, Command, ExitStatus, Stdio},
    sync::{mpsc::{self, Receiver, Sender}, Arc},
    thread,
};

pub type ProcessId = u64;

/// Runs a bounded helper with private input.  Callers receive only a status
/// description, never the supplied input, so credentials cannot leak into an
/// error or an argv-derived message.
pub fn run_with_stdin(command: &[String], input: &[u8]) -> Result<Vec<u8>, String> {
    let (program, arguments) = command.split_first().ok_or_else(|| "sudo helper command is empty".to_owned())?;
    let mut child = Command::new(program)
        .args(arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("sudo helper could not start: {error}"))?;
    // `tee` mirrors its input to stdout. Drain that pipe while a dedicated
    // writer feeds stdin, otherwise a large privileged save could block with
    // both pipes full.
    let mut stdin = child.stdin.take().expect("stdin piped");
    let input = input.to_vec();
    let writer = thread::spawn(move || stdin.write_all(&input));
    let output = child.wait_with_output().map_err(|error| format!("sudo helper failed: {error}"))?;
    writer.join().map_err(|_| "sudo helper input thread panicked".to_owned())?
        .map_err(|error| format!("sudo helper input failed: {error}"))?;
    if output.status.success() { Ok(output.stdout) }
    else { Err(format!("sudo helper failed with status {}", output.status)) }
}

#[derive(Debug, Clone)]
pub struct ProcessOutput {
    pub id: ProcessId,
    pub generation: u64,
    pub line: String,
}

/// Terminal state for a child started with [`ProcessManager::spawn_with_input`].
#[derive(Debug, Clone)]
pub struct ProcessCompletion {
    pub id: ProcessId,
    pub generation: u64,
    pub status: ExitStatus,
    pub stderr: String,
}

struct InputProcess {
    generation: u64,
    status: Option<ExitStatus>,
    stdout_finished: bool,
    stderr: Receiver<String>,
}

enum Event {
    Line(ProcessOutput),
    /// The reader reached end of output (the child is reaped separately with try_wait).
    Finished,
    InputStdoutFinished(ProcessId),
}

/// Owns explicitly spawned children and their stdout readers.
pub struct ProcessManager {
    next_id: ProcessId,
    children: HashMap<ProcessId, Child>,
    sender: Sender<Event>,
    receiver: Receiver<Event>,
    input_processes: HashMap<ProcessId, InputProcess>,
    wake: Option<Arc<dyn Fn() + Send + Sync>>,
}

impl ProcessManager {
    /// Does not start processes or access OS resources.
    pub fn new() -> Self {
        let (sender, receiver) = mpsc::channel();
        Self { next_id: 1, children: HashMap::new(), sender, receiver, input_processes: HashMap::new(), wake: None }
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

    /// Starts a child with private stdin, line-streamed stdout, and terminal stderr/status.
    /// Existing [`Self::spawn`] callers never receive a completion.
    pub fn spawn_with_input(&mut self, command: &mut Command, generation: u64, input: Vec<u8>) -> Result<ProcessId, String> {
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = command.spawn().map_err(|error| {
            let program = command.get_program().to_string_lossy().into_owned();
            if error.kind() == std::io::ErrorKind::NotFound { format!("Searching for program: No such file or directory, {program}") }
            else { format!("could not start {program}: {error}") }
        })?;
        let stdin = child.stdin.take().expect("stdin was piped");
        thread::spawn(move || { let mut stdin = stdin; let _ = stdin.write_all(&input); });
        let stdout = child.stdout.take().expect("stdout was piped");
        let stderr = child.stderr.take().expect("stderr was piped");
        let id = self.next_id; self.next_id += 1;
        let sender = self.sender.clone(); let wake = self.wake.clone();
        thread::spawn(move || {
            let mut reader = BufReader::new(stdout); let mut bytes = Vec::new();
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
            let _ = sender.send(Event::InputStdoutFinished(id));
            if let Some(wake) = &wake { wake(); }
        });
        let (stderr_sender, stderr_receiver) = mpsc::channel(); let stderr_wake = self.wake.clone();
        thread::spawn(move || {
            let mut bytes = Vec::new(); let _ = BufReader::new(stderr).read_to_end(&mut bytes);
            let _ = stderr_sender.send(String::from_utf8_lossy(&bytes).into_owned());
            if let Some(wake) = &stderr_wake { wake(); }
        });
        self.children.insert(id, child);
        self.input_processes.insert(id, InputProcess { generation, status: None, stdout_finished: false, stderr: stderr_receiver });
        Ok(id)
    }

    /// Drains ready output and input-process terminal events without waiting.
    pub fn drain_with_completion(&mut self, mut on_line: impl FnMut(ProcessOutput), mut on_completion: impl FnMut(ProcessCompletion)) -> bool {
        let mut changed = false;
        while let Ok(event) = self.receiver.try_recv() {
            changed = true;
            match event {
                Event::Line(output) => on_line(output),
                Event::Finished => {}
                Event::InputStdoutFinished(id) => { if let Some(process) = self.input_processes.get_mut(&id) { process.stdout_finished = true; } }
            }
        }
        // EOF on stdout does not mean the child exited: it may keep running with stdout
        // closed. Reap only children whose status is already available.
        let input_ids = self.input_processes.keys().copied().collect::<Vec<_>>();
        for id in input_ids {
            let Some(child) = self.children.get_mut(&id) else { continue; };
            if let Some(status) = child.try_wait().ok().flatten() { self.input_processes.get_mut(&id).expect("input child is tracked").status = Some(status); }
        }
        let completed = self.input_processes.iter_mut().filter_map(|(&id, process)| {
            let status = process.status?; if !process.stdout_finished { return None; }
            process.stderr.try_recv().ok().map(|stderr| (id, ProcessCompletion { id, generation: process.generation, status, stderr }))
        }).collect::<Vec<_>>();
        for (id, completion) in completed { self.children.remove(&id); self.input_processes.remove(&id); on_completion(completion); changed = true; }
        let exited = self.children.iter_mut().filter_map(|(&id, child)| (!self.input_processes.contains_key(&id)).then(|| child.try_wait().ok().flatten().map(|_| id)).flatten()).collect::<Vec<_>>();
        for id in exited { self.children.remove(&id); changed = true; }
        changed
    }

    /// Drains ready stdout without exposing terminal events for legacy children.
    pub fn drain(&mut self, on_line: impl FnMut(ProcessOutput)) -> bool { self.drain_with_completion(on_line, |_| {}) }

    pub fn kill(&mut self, id: ProcessId) {
        self.input_processes.remove(&id);
        if let Some(mut child) = self.children.remove(&id) {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    pub fn kill_all(&mut self) {
        self.input_processes.clear();
        for (_, mut child) in self.children.drain() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    pub fn live_count(&self) -> usize { self.children.len() }

    /// Whether an input process needs periodic polling for its exit status.
    pub fn has_input_processes(&self) -> bool { !self.input_processes.is_empty() }

    /// Whether a particular explicitly spawned child is still owned by this manager.
    pub fn is_live(&self, id: ProcessId) -> bool { self.children.contains_key(&id) }
}

impl Default for ProcessManager { fn default() -> Self { Self::new() } }
impl Drop for ProcessManager { fn drop(&mut self) { self.kill_all(); } }
