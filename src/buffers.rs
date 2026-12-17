//! Buffer list and current buffer (milestone 2, T3).

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use crate::buffer::Buffer;

const SCRATCH: &str = "*scratch*";
const MESSAGES: &str = "*Messages*";

/// Named buffers ordered by most recent selection, with the current buffer first.
pub struct BufferList {
    buffers: Vec<Buffer>,
    /// True only for the standard scratch slot this list created itself.
    scratch_owned: bool,
    backup_directory: Option<PathBuf>,
    undo_directory: Option<PathBuf>,
}

impl BufferList {
    /// Creates a buffer list containing `buffer`, `*scratch*`, and `*Messages*`.
    pub fn new(mut buffer: Buffer) -> Self {
        let mut buffers = Vec::new();
        let scratch_owned = if buffer.file_path().is_none() && buffer.name() == SCRATCH {
            // `Editor::new` always receives an embedding-owned buffer; preserve it
            // exactly, even when it happens to carry the conventional scratch name.
            buffers.push(buffer);
            false
        } else {
            let name = buffer.name().to_string();
            buffer.set_name(name);
            let directory = buffer.default_directory().map(Path::to_path_buf);
            buffers.push(buffer);
            let mut scratch = Buffer::scratch();
            scratch.set_default_directory(directory);
            buffers.push(scratch);
            true
        };
        let directory = buffers[0].default_directory().map(Path::to_path_buf);
        let mut messages = named_empty(MESSAGES);
        messages.set_default_directory(directory);
        buffers.push(messages);
        Self { buffers, scratch_owned, backup_directory: None, undo_directory: None }
    }

    /// Returns the current buffer.
    pub fn current(&self) -> &Buffer {
        &self.buffers[0]
    }

    /// Returns the current buffer mutably.
    pub fn current_mut(&mut self) -> &mut Buffer {
        &mut self.buffers[0]
    }

    /// Replaces the selected buffer in place, preserving window selection and
    /// the display name used by an in-progress `sudo-edit` reopen.
    pub(crate) fn replace_current(&mut self, mut buffer: Buffer) {
        let name = self.buffers[0].name().to_owned();
        buffer.set_name(name);
        self.buffers[0] = buffer;
    }

    /// Finds an open buffer by its unique display name without changing selection order.
    pub fn get(&self, name: &str) -> Option<&Buffer> {
        self.buffers.iter().find(|buffer| buffer.name() == name)
    }

    /// Finds an open buffer mutably without changing selection order.
    pub fn get_mut(&mut self, name: &str) -> Option<&mut Buffer> {
        self.buffers.iter_mut().find(|buffer| buffer.name() == name)
    }

    /// Kills the selected buffer and selects the next most-recent buffer.
    /// The standard list always contains scratch and Messages, so this keeps a current buffer.
    pub(crate) fn kill_current(&mut self) -> bool {
        if self.buffers.len() <= 1 { return false; }
        if self.buffers[0].name() == SCRATCH { self.scratch_owned = false; }
        self.buffers.remove(0);
        true
    }

    /// Removes a non-current buffer by name. The selected buffer is never removed.
    pub fn remove_noncurrent(&mut self, name: &str) -> bool {
        self.buffers.iter().position(|buffer| buffer.name() == name).filter(|index| *index != 0)
            .map(|index| { self.buffers.remove(index); true }).unwrap_or(false)
    }

    /// Removes the buffer still visiting `path`, without selecting another buffer first.
    /// Returns whether the removed buffer was selected.
    pub(crate) fn remove_file_buffer(&mut self, path: &Path) -> Option<bool> {
        let index = self.buffers.iter().position(|buffer| buffer.file_path() == Some(path))?;
        if self.buffers.len() <= 1 { return None; }
        if self.buffers[index].name() == SCRATCH { self.scratch_owned = false; }
        self.buffers.remove(index);
        Some(index == 0)
    }

    /// Reports whether a buffer still visits exactly `path`.
    pub(crate) fn visits_exact_file(&self, path: &Path) -> bool {
        self.buffers.iter().any(|buffer| buffer.file_path() == Some(path))
    }

    /// Gets the buffer which still visits exactly `path`.
    pub(crate) fn file_buffer_mut(&mut self, path: &Path) -> Option<&mut Buffer> {
        self.buffers.iter_mut().find(|buffer| buffer.file_path() == Some(path))
    }

    /// Saves the still-live file buffer identified when an asynchronous prompt began.
    pub(crate) fn save_file_buffer(&mut self, path: &Path) -> Result<(), String> {
        let canonical = canonical_file_path(path);
        let buffer = self.buffers.iter_mut().find(|buffer| buffer.file_path().is_some_and(|file| canonical_file_path(file) == canonical))
            .ok_or_else(|| format!("File buffer is no longer visiting {}", path.display()))?;
        buffer.save().map(|_| ()).map_err(|error| error.to_string())
    }

    /// Returns buffer names in most-recently-selected order.
    pub fn names(&self) -> Vec<String> {
        self.buffers.iter().map(|buffer| buffer.name().to_string()).collect()
    }

    /// Returns the most recently selected buffer other than the current buffer.
    pub fn other_buffer(&self) -> Option<&Buffer> {
        self.buffers.get(1)
    }

    /// Selects `name`, moving it to the front of the recency list.
    pub fn switch_to(&mut self, name: &str) -> bool {
        let Some(index) = self.buffers.iter().position(|buffer| buffer.name() == name) else {
            return false;
        };
        self.select(index);
        true
    }

    /// Returns an existing non-file buffer named `name`, or creates one without selecting it.
    pub fn get_or_create(&mut self, name: &str) -> &mut Buffer {
        if let Some(index) = self.buffers.iter().position(|buffer| buffer.name() == name) {
            return &mut self.buffers[index];
        }
        let name = self.unique_name(name);
        let mut buffer = named_empty(&name);
        // Like Emacs, a new buffer inherits the default-directory of the buffer you were in.
        buffer.set_default_directory(self.current().default_directory().map(Path::to_path_buf));
        self.buffers.push(buffer);
        self.buffers.last_mut().expect("buffer was just added")
    }

    /// Selects the standard Ruby scratch buffer, recreating it after it was killed.
    pub(crate) fn switch_to_scratch(&mut self) {
        if let Some(index) = self.buffers.iter().position(|buffer| buffer.name() == SCRATCH) {
            self.select(index);
        } else {
            let directory = self.current().default_directory().map(Path::to_path_buf);
            let mut scratch = Buffer::scratch();
            scratch.set_default_directory(directory);
            self.buffers.push(scratch);
            self.scratch_owned = true;
            let index = self.buffers.len() - 1;
            self.select(index);
        }
    }

    /// Creates a new empty buffer with a display name unique among all buffers.
    /// Unlike `get_or_create`, this never returns a same-named existing buffer.
    pub(crate) fn create_unique(&mut self, preferred: &str) -> &mut Buffer {
        let name = self.unique_name(preferred);
        let mut buffer = named_empty(&name);
        buffer.set_default_directory(self.current().default_directory().map(Path::to_path_buf));
        self.buffers.push(buffer);
        self.buffers.last_mut().expect("buffer was just added")
    }

    /// Whether an open buffer visits `path`, after resolving relative and symlink spellings.
    pub fn visits_file(&self, path: impl AsRef<Path>) -> bool {
        let path = canonical_file_path(path.as_ref());
        self.buffers.iter().any(|buffer| buffer.file_path().is_some_and(|existing| canonical_file_path(existing) == path))
    }

    /// Selects an already-open file buffer, or opens and selects a new one.
    pub fn find_file(&mut self, path: impl AsRef<Path>) -> io::Result<&mut Buffer> {
        let path = path.as_ref();
        let canonical = canonical_file_path(path);
        if let Some(index) = self.buffers.iter().position(|buffer| {
            buffer.file_path().is_some_and(|existing| canonical_file_path(existing) == canonical)
        }) {
            self.select(index);
            return Ok(self.current_mut());
        }

        if let Some(parent) = path.parent() {
            if let Some(not_directory) = parent.ancestors().find(|ancestor| ancestor.exists() && !ancestor.is_dir()) {
                return Err(io::Error::other(format!("File exists: {}", not_directory.display())));
            }
            fs::create_dir_all(parent)?;
        }

        let mut buffer = Buffer::open(path)?;
        buffer.set_backup_directory(self.backup_directory.clone());
        buffer.set_undo_directory(self.undo_directory.clone());
        let name = self.unique_name(buffer.name());
        buffer.set_name(name);
        self.buffers.insert(0, buffer);
        Ok(self.current_mut())
    }

    /// Configures the backup directory for every current and future file buffer.
    pub(crate) fn set_backup_directory(&mut self, directory: Option<PathBuf>) {
        self.backup_directory = directory.clone();
        for buffer in &mut self.buffers { buffer.set_backup_directory(directory.clone()); }
    }

    /// Configures versioned undo persistence for current and future file buffers.
    pub fn set_undo_directory(&mut self, directory: Option<PathBuf>) {
        self.undo_directory = directory.clone();
        for buffer in &mut self.buffers { buffer.set_undo_directory(directory.clone()); }
    }

    /// Starts an undo group in every buffer (a command may edit more than one).
    pub(crate) fn begin_undo_groups(&mut self) {
        for buffer in &mut self.buffers { buffer.begin_undo_group(); }
    }

    /// Closes the undo group of every buffer; buffers the command did not edit get none.
    pub(crate) fn finish_undo_groups(&mut self, amalgamate: bool) -> Option<String> {
        self.buffers.iter_mut()
            .filter_map(|buffer| buffer.finish_undo_group(amalgamate).then(|| buffer.name().to_owned()))
            .next()
    }

    /// Mutable file buffers for bounded global auto-revert metadata sweeps.
    pub(crate) fn file_buffers_mut(&mut self) -> impl Iterator<Item = &mut Buffer> {
        self.buffers.iter_mut().filter(|buffer| buffer.file_path().is_some())
    }

    /// Whether at least one visited file needs global auto-revert polling.
    pub(crate) fn has_file_buffer(&self) -> bool { self.buffers.iter().any(|buffer| buffer.file_path().is_some()) }

    /// Snapshot of every file buffer's path and point for save-place persistence at quit.
    pub(crate) fn file_places(&self) -> Vec<(PathBuf, usize)> {
        self.buffers.iter().filter_map(|buffer| buffer.file_path().map(|path| (path.to_path_buf(), buffer.point_char_index()))).collect()
    }

    /// Modified sudo-backed targets, saved by the editor's password-routed path.
    pub(crate) fn modified_sudo_targets(&self) -> Vec<PathBuf> {
        self.buffers.iter().filter(|buffer| buffer.is_modified()).filter_map(|buffer| buffer.sudo_target().map(Path::to_path_buf)).collect()
    }

    pub(crate) fn sudo_contents(&self, target: &Path) -> Option<String> {
        self.buffers.iter().find(|buffer| buffer.sudo_target() == Some(target)).map(Buffer::contents)
    }

    pub(crate) fn mark_sudo_saved(&mut self, target: &Path) -> bool {
        let Some(buffer) = self.buffers.iter_mut().find(|buffer| buffer.sudo_target() == Some(target)) else { return false; };
        buffer.mark_sudo_saved();
        true
    }

    /// Whether any file-backed buffer has unsaved edits.
    pub fn has_modified_file_buffer(&self) -> bool {
        self.buffers.iter().any(|buffer| buffer.file_path().is_some() && buffer.is_modified())
    }

    /// Saves every modified file-backed buffer. Every buffer is attempted even if one
    /// fails; the first failure is returned as `"<buffer name>: <error>"`.
    pub fn save_modified_file_buffers(&mut self) -> Result<(), String> {
        let mut first_error = None;
        for buffer in &mut self.buffers {
            if buffer.file_path().is_some()
                && buffer.sudo_target().is_none()
                && buffer.is_modified()
                && let Err(error) = buffer.save()
            {
                first_error.get_or_insert_with(|| format!("{}: {error}", buffer.name()));
            }
        }
        first_error.map_or(Ok(()), Err)
    }

    fn select(&mut self, index: usize) {
        if index != 0 {
            let buffer = self.buffers.remove(index);
            self.buffers.insert(0, buffer);
        }
    }

    fn unique_name(&self, preferred: &str) -> String {
        if !self.buffers.iter().any(|buffer| buffer.name() == preferred) {
            return preferred.to_string();
        }
        for number in 2.. {
            let candidate = format!("{preferred}<{number}>");
            if !self.buffers.iter().any(|buffer| buffer.name() == candidate) {
                return candidate;
            }
        }
        unreachable!("unbounded integer range always finds a buffer name")
    }
}

fn named_empty(name: &str) -> Buffer {
    let mut buffer = Buffer::new();
    buffer.set_name(name.to_string());
    buffer
}

fn absolute_path(path: &Path) -> io::Result<PathBuf> {
    if path.is_absolute() { Ok(path.to_path_buf()) } else { Ok(std::env::current_dir()?.join(path)) }
}

fn canonical_file_path(path: &Path) -> PathBuf {
    fs::canonicalize(path).or_else(|_| absolute_path(path)).unwrap_or_else(|_| path.to_path_buf())
}
