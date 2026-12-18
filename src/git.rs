//! Asynchronous Git commands and their Magit-style process logs.
//!
//! [`GitManager`] never waits on the GUI thread.  Each child has independent stdout and stderr
//! readers, and [`GitManager::poll`] is the sole completion handoff for the editor loop.
//! Mutations are serialized per repository; reads start immediately, and refreshes retain at
//! most one queued request while another refresh for that repository is running.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    ffi::OsString,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{atomic::{AtomicUsize, Ordering}, mpsc::{self, Receiver, Sender}, Arc},
    thread,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GitCommandKind { Read, Mutation, Refresh }

#[derive(Debug, Clone)]
pub struct GitCommand {
    pub repository: PathBuf,
    pub arguments: Vec<String>,
    pub stdin: Option<Vec<u8>>,
    environment: Option<Vec<(OsString, OsString)>>,
    pub kind: GitCommandKind,
    request_id: Option<u64>,
    tag: Option<String>,
    operation_id: Option<u64>,
}

impl GitCommand {
    pub fn new(repository: impl Into<PathBuf>, arguments: Vec<String>, kind: GitCommandKind) -> Self {
        Self { repository: repository.into(), arguments, stdin: None, environment: None, kind, request_id: None, tag: None, operation_id: None }
    }
    pub fn with_stdin(mut self, stdin: impl Into<Vec<u8>>) -> Self { self.stdin = Some(stdin.into()); self }
    /// Correlates a completion with an editor-owned asynchronous request.
    pub fn with_request_id(mut self, request_id: u64) -> Self { self.request_id = Some(request_id); self }
    /// Associates a completion with an editor-owned logical subrequest.
    pub fn with_tag(mut self, tag: impl Into<String>) -> Self { self.tag = Some(tag.into()); self }
    /// Associates this command with an editor-owned mutation workflow.
    pub fn with_operation_id(mut self, operation_id: u64) -> Self { self.operation_id = Some(operation_id); self }
    /// Replaces the inherited environment.  Tests use this to isolate Git configuration.
    pub fn with_environment(mut self, environment: Vec<(OsString, OsString)>) -> Self { self.environment = Some(environment); self }
    /// Supplies an environment only when the command has no explicit override.
    pub fn with_default_environment(mut self, environment: Vec<(OsString, OsString)>) -> Self {
        if self.environment.is_none() { self.environment = Some(environment); }
        self
    }
}

#[derive(Debug, Clone)]
pub struct GitCompletion {
    pub repository: Option<PathBuf>,
    pub arguments: Vec<String>,
    pub stdout: String,
    pub stderr: String,
    pub status: i32,
    pub request_id: Option<u64>,
    pub tag: Option<String>,
    pub operation_id: Option<u64>,
    process_buffer_name: String,
    discovery: bool,
    kind: GitCommandKind,
}

impl GitCompletion {
    pub fn process_buffer_name(&self) -> &str { &self.process_buffer_name }

    pub fn echo_message(&self) -> String {
        if self.discovery && self.status != 0 { return "Not inside a Git repository".into(); }
        if self.status == 0 { return String::new(); }
        let summary = self.stderr.lines().chain(self.stdout.lines()).find_map(error_summary)
            .unwrap_or_else(|| format!("git {} failed with code {}", self.arguments.join(" "), self.status));
        format!("Git error: {summary} [Type $ to see #<buffer {}> for details]", self.process_buffer_name)
    }
}

pub struct GitManager {
    sender: Sender<GitCompletion>,
    receiver: Receiver<GitCompletion>,
    mutations: VecDeque<GitCommand>,
    active_mutations: HashSet<PathBuf>,
    /// A workflow reserves this repository's mutation slot across its asynchronous phases.
    workflow_locks: HashMap<PathBuf, u64>,
    active_refreshes: HashSet<PathBuf>,
    pending_refreshes: HashMap<PathBuf, GitCommand>,
    process_logs: HashMap<PathBuf, String>,
    wake: Option<Arc<dyn Fn() + Send + Sync>>,
    live: Arc<AtomicUsize>,
}

impl GitManager {
    pub fn new() -> Self {
        let (sender, receiver) = mpsc::channel();
        Self { sender, receiver, mutations: VecDeque::new(), active_mutations: HashSet::new(), workflow_locks: HashMap::new(), active_refreshes: HashSet::new(), pending_refreshes: HashMap::new(), process_logs: HashMap::new(), wake: None, live: Arc::new(AtomicUsize::new(0)) }
    }

    pub fn set_wake(&mut self, wake: Option<Arc<dyn Fn() + Send + Sync>>) { self.wake = wake; }

    /// Starts a workflow and reserves the repository mutation slot until `finish_workflow`.
    pub fn begin_workflow(&mut self, command: GitCommand, operation_id: u64) -> Result<(), String> {
        let repository = command.repository.clone();
        if self.workflow_locks.contains_key(&repository) { return Err("Git is busy".into()); }
        self.workflow_locks.insert(repository.clone(), operation_id);
        if let Err(error) = self.run(command.with_operation_id(operation_id)) {
            self.workflow_locks.remove(&repository);
            return Err(error);
        }
        Ok(())
    }

    /// Releases a completed workflow and starts the next ordinary mutation, if any.
    pub fn finish_workflow(&mut self, repository: &Path, operation_id: u64) {
        if self.workflow_locks.get(repository) != Some(&operation_id) { return; }
        self.workflow_locks.remove(repository);
        self.start_next_mutation(repository);
    }

    /// Queues or starts a command without waiting for any child output or exit status.
    pub fn run(&mut self, command: GitCommand) -> Result<(), String> {
        match command.kind {
            GitCommandKind::Read => self.spawn(command),
            GitCommandKind::Mutation => {
                let locked_by_another_workflow = self.workflow_locks.get(&command.repository).is_some_and(|id| command.operation_id != Some(*id));
                if locked_by_another_workflow || self.active_mutations.contains(&command.repository) { self.mutations.push_back(command); Ok(()) }
                else {
                    let repository = command.repository.clone();
                    self.active_mutations.insert(repository.clone());
                    if let Err(error) = self.spawn(command) { self.active_mutations.remove(&repository); Err(error) } else { Ok(()) }
                }
            }
            GitCommandKind::Refresh => {
                if self.active_refreshes.contains(&command.repository) {
                    self.pending_refreshes.entry(command.repository.clone()).or_insert(command);
                    Ok(())
                } else {
                    let repository = command.repository.clone();
                    self.active_refreshes.insert(repository.clone());
                    if let Err(error) = self.spawn(command) { self.active_refreshes.remove(&repository); Err(error) } else { Ok(()) }
                }
            }
        }
    }

    /// Resolves `git rev-parse --show-toplevel` through the normal asynchronous completion queue.
    pub fn discover(&mut self, directory: impl Into<PathBuf>, environment: Vec<(OsString, OsString)>) -> Result<(), String> {
        let directory = directory.into();
        let command = GitCommand::new(&directory, vec!["rev-parse".into(), "--show-toplevel".into()], GitCommandKind::Read).with_environment(environment);
        self.spawn_discovery(command)
    }

    /// Drains completed commands without waiting.  Completion callbacks always run on the caller,
    /// which is the editor's GUI-loop thread.
    pub fn poll(&mut self, mut completion: impl FnMut(GitCompletion)) -> bool {
        let mut changed = false;
        while let Ok(result) = self.receiver.try_recv() {
            // A command stays live until its completion is delivered here, so a zero live count
            // means no result is still waiting in the channel.
            self.live.fetch_sub(1, Ordering::AcqRel);
            changed = true;
            if !result.discovery { self.record(&result); }
            let repository = result.repository.clone();
            let kind = (!result.discovery).then_some(result.kind);
            completion(result);
            if let (Some(repository), Some(kind)) = (repository, kind) {
                match kind {
                    GitCommandKind::Mutation => {
                        self.active_mutations.remove(&repository);
                        self.start_next_mutation(&repository);
                    }
                    GitCommandKind::Refresh => {
                        self.active_refreshes.remove(&repository);
                        if let Some(command) = self.pending_refreshes.remove(&repository) {
                            self.active_refreshes.insert(repository.clone());
                            if let Err(error) = self.spawn(command.clone()) { self.active_refreshes.remove(&repository); self.enqueue_spawn_failure(command, error); }
                        }
                    }
                    GitCommandKind::Read => {}
                }
            }
        }
        changed
    }

    fn start_next_mutation(&mut self, repository: &Path) {
        let lock = self.workflow_locks.get(repository).copied();
        let Some(index) = self.mutations.iter().position(|command| command.repository == repository && (lock.is_none() || command.operation_id == lock)) else { return; };
        let command = self.mutations.remove(index).expect("queued command index exists");
        self.active_mutations.insert(repository.to_path_buf());
        if let Err(error) = self.spawn(command.clone()) {
            self.active_mutations.remove(repository);
            self.enqueue_spawn_failure(command, error);
        }
    }

    fn enqueue_spawn_failure(&self, command: GitCommand, error: String) {
        self.live.fetch_add(1, Ordering::Release);
        let name = format!("magit-process: {}", command.repository.file_name().unwrap_or_default().to_string_lossy());
        let _ = self.sender.send(GitCompletion { repository: Some(command.repository), arguments: command.arguments, stdout: String::new(), stderr: error, status: 1, request_id: command.request_id, tag: command.tag, operation_id: command.operation_id, process_buffer_name: name, discovery: false, kind: command.kind });
    }

    pub fn process_buffer(&self, repository: &Path) -> Option<&str> { self.process_logs.get(repository).map(String::as_str) }
    pub fn live_count(&self) -> usize { self.live.load(Ordering::Acquire) }

    fn spawn(&self, command: GitCommand) -> Result<(), String> { spawn(command, false, self.sender.clone(), self.wake.clone(), Arc::clone(&self.live)) }
    fn spawn_discovery(&self, command: GitCommand) -> Result<(), String> { spawn(command, true, self.sender.clone(), self.wake.clone(), Arc::clone(&self.live)) }

    fn record(&mut self, result: &GitCompletion) {
        let repository = result.repository.as_ref().expect("regular result has repository");
        let log = self.process_logs.entry(repository.clone()).or_insert_with(|| "\n".into());
        log.push_str(&format!("{:>3} git … {}\n", result.status, result.arguments.join(" ").replace(':', "\\:")));
        log.push_str(&result.stdout);
        log.push_str(&result.stderr);
        if !(result.stdout.is_empty() && result.stderr.is_empty()) && !log.ends_with('\n') { log.push('\n'); }
    }
}

impl Default for GitManager { fn default() -> Self { Self::new() } }

fn spawn(command: GitCommand, discovery: bool, sender: Sender<GitCompletion>, wake: Option<Arc<dyn Fn() + Send + Sync>>, live: Arc<AtomicUsize>) -> Result<(), String> {
    let mut child_command = Command::new("git");
    child_command.args(&command.arguments).current_dir(&command.repository).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    if let Some(environment) = &command.environment { child_command.env_clear().envs(environment.iter().cloned()); }
    let mut child = child_command.spawn().map_err(|error| format!("could not start git: {error}"))?;
    live.fetch_add(1, Ordering::Release);
    let stdout = child.stdout.take().expect("stdout is piped");
    let stderr = child.stderr.take().expect("stderr is piped");
    let stdin = child.stdin.take();
    let input = command.stdin.clone();
    thread::spawn(move || {
        let out_reader = thread::spawn(move || read_all(stdout));
        let err_reader = thread::spawn(move || read_all(stderr));
        let input_writer = thread::spawn(move || if let (Some(mut stdin), Some(input)) = (stdin, input) { let _ = stdin.write_all(&input); });
        let status = child.wait().ok().and_then(|status| status.code()).unwrap_or(-1);
        let _ = input_writer.join();
        let stdout = String::from_utf8_lossy(&out_reader.join().unwrap_or_default()).into_owned();
        let stderr = String::from_utf8_lossy(&err_reader.join().unwrap_or_default()).into_owned();
        let repository = if discovery && status == 0 { Some(PathBuf::from(stdout.trim_end())) } else if discovery { None } else { Some(command.repository.clone()) };
        let name_root = repository.as_ref().unwrap_or(&command.repository);
        let process_buffer_name = format!("magit-process: {}", name_root.file_name().unwrap_or_default().to_string_lossy());
        // The live count drops when poll() delivers this completion, not when the process exits.
        if sender.send(GitCompletion { repository, arguments: command.arguments, stdout, stderr, status, request_id: command.request_id, tag: command.tag, operation_id: command.operation_id, process_buffer_name, discovery, kind: command.kind }).is_err() {
            live.fetch_sub(1, Ordering::Release);
        }
        if let Some(wake) = wake { wake(); }
    });
    Ok(())
}

fn read_all(mut reader: impl Read) -> Vec<u8> { let mut bytes = Vec::new(); let _ = reader.read_to_end(&mut bytes); bytes }

/// Magit's `magit-process-error-message-regexps`: retain the first stderr/stdout
/// line matching one of its summaries, rather than falling back to a command echo.
fn error_summary(line: &str) -> Option<String> {
    if line == "*ERROR*: Canceled by user" { return Some(line.to_owned()); }
    if let Some(summary) = ["error: ", "fatal: ", "git: "].into_iter().find_map(|prefix| line.strip_prefix(prefix)) {
        return Some(summary.to_owned());
    }
    // Git's rebase helper can prefix this diagnostic (for example with an
    // ANSI sequence) before writing it to the process buffer.
    if let Some(start) = line.find("could not apply ") { return Some(line[start..].to_owned()); }
    line.strip_prefix("Cannot rebase:").map(|_| line.to_owned())
}
