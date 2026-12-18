//! Asynchronous, per-project `direnv export json` environments.

use std::{collections::HashMap, ffi::OsString, fs, path::{Path, PathBuf}, process::Command, sync::mpsc::{self, Receiver, Sender}, thread, time::SystemTime};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status { None, Running, On, Denied, Error }

impl Status { pub fn lighter(self) -> &'static str { match self { Self::None => " envrc[none]", Self::Running => " envrc[none*]", Self::On => " envrc[on]", Self::Denied => " envrc[denied]", Self::Error => " envrc[error]" } } }

#[derive(Clone)]
struct Entry { mtime: Option<SystemTime>, status: Status, environment: Option<Vec<(OsString, OsString)>> }
struct Completed { directory: PathBuf, mtime: Option<SystemTime>, result: Result<Vec<(OsString, OsString)>, Status> }

/// Cache and worker handoff. All mutation except child execution happens on the UI thread.
pub struct Manager { entries: HashMap<PathBuf, Entry>, pending: HashMap<PathBuf, Option<SystemTime>>, sender: Sender<Completed>, receiver: Receiver<Completed> }

impl Manager {
    pub fn new() -> Self { let (sender, receiver) = mpsc::channel(); Self { entries: HashMap::new(), pending: HashMap::new(), sender, receiver } }
    pub fn directory(path: Option<&Path>, default: Option<&Path>) -> Option<PathBuf> {
        path.and_then(Path::parent).or(default)
            .and_then(|start| start.ancestors().find(|dir| dir.join(".envrc").is_file()).map(Path::to_path_buf))
    }
    fn mtime(directory: &Path) -> Option<SystemTime> { fs::metadata(directory.join(".envrc")).ok()?.modified().ok() }
    pub fn request(&mut self, path: Option<&Path>, default: Option<&Path>) -> Status {
        let Some(directory) = Self::directory(path, default) else { return Status::None; };
        let mtime = Self::mtime(&directory);
        if let Some(entry) = self.entries.get(&directory) && entry.mtime == mtime { return entry.status; }
        if self.pending.get(&directory) == Some(&mtime) { return Status::Running; }
        self.pending.insert(directory.clone(), mtime);
        let sender = self.sender.clone();
        thread::spawn(move || {
            let result = Command::new("direnv").args(["export", "json"]).current_dir(&directory).output().map_err(|error| {
                if error.kind() == std::io::ErrorKind::NotFound { Status::None } else { Status::Error }
            }).and_then(|output| {
                if !output.status.success() { return Err(Status::Denied); }
                let json: serde_json::Value = serde_json::from_slice(&output.stdout).map_err(|_| Status::Error)?;
                let object = json.as_object().ok_or(Status::Error)?;
                Ok(object.iter().filter_map(|(key, value)| value.as_str().map(|value| (OsString::from(key), OsString::from(value)))).collect())
            });
            let _ = sender.send(Completed { directory, mtime, result });
        });
        Status::Running
    }
    /// Trusts this directory, then exports its resulting environment asynchronously.
    pub fn allow(&mut self, path: Option<&Path>, default: Option<&Path>) -> Status {
        let Some(directory) = Self::directory(path, default) else { return Status::None; };
        let mtime = Self::mtime(&directory);
        self.entries.remove(&directory);
        if self.pending.get(&directory) == Some(&mtime) { return Status::Running; }
        self.pending.insert(directory.clone(), mtime);
        let sender = self.sender.clone();
        thread::spawn(move || {
            let result = Command::new("direnv").arg("allow").arg(&directory).current_dir(&directory).status().map_err(|error| if error.kind() == std::io::ErrorKind::NotFound { Status::None } else { Status::Error })
                .and_then(|status| if status.success() { Ok(()) } else { Err(Status::Denied) })
                .and_then(|_| Command::new("direnv").args(["export", "json"]).current_dir(&directory).output().map_err(|error| if error.kind() == std::io::ErrorKind::NotFound { Status::None } else { Status::Error }))
                .and_then(|output| { if !output.status.success() { return Err(Status::Denied); } let json: serde_json::Value = serde_json::from_slice(&output.stdout).map_err(|_| Status::Error)?; let object = json.as_object().ok_or(Status::Error)?; Ok(object.iter().filter_map(|(key, value)| value.as_str().map(|value| (OsString::from(key), OsString::from(value)))).collect()) });
            let _ = sender.send(Completed { directory, mtime, result });
        });
        Status::Running
    }
    pub fn poll(&mut self) -> bool { let mut changed = false; while let Ok(done) = self.receiver.try_recv() { self.pending.remove(&done.directory); let (status, environment) = match done.result { Ok(environment) => (Status::On, Some(environment)), Err(status) => (status, None) }; self.entries.insert(done.directory, Entry { mtime: done.mtime, status, environment }); changed = true; } changed }
    pub fn environment(&self, path: Option<&Path>, default: Option<&Path>) -> Option<Vec<(OsString, OsString)>> { let directory = Self::directory(path, default)?; self.entries.get(&directory)?.environment.clone() }
    pub fn status(&self, path: Option<&Path>, default: Option<&Path>) -> Status { let Some(directory) = Self::directory(path, default) else { return Status::None; }; self.pending.contains_key(&directory).then_some(Status::Running).or_else(|| self.entries.get(&directory).map(|entry| entry.status)).unwrap_or(Status::None) }
    pub fn invalidate(&mut self, path: Option<&Path>, default: Option<&Path>) { if let Some(directory) = Self::directory(path, default) { self.entries.remove(&directory); self.pending.remove(&directory); } }
}
impl Default for Manager { fn default() -> Self { Self::new() } }
