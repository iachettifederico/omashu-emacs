//! Rope-backed text buffer and file persistence (T3).

use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

use ropey::Rope;

static TEMPFILE_COUNTER: AtomicUsize = AtomicUsize::new(0);

/// Editable text, its optional backing file, and point as a character offset.
pub struct Buffer {
    name: String,
    text: Rope,
    path: Option<PathBuf>,
    point: usize,
    modified: bool,
    goal_column: Option<usize>,
}

impl Buffer {
    /// Creates an empty buffer that is not associated with a file.
    pub fn new() -> Self {
        Self {
            name: "*scratch*".into(),
            text: Rope::new(),
            path: None,
            point: 0,
            modified: false,
            goal_column: None,
        }
    }

    /// Opens `path`, or creates an empty buffer associated with it when absent.
    pub fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        let path = path.as_ref().to_path_buf();
        match fs::read_to_string(&path) {
            Ok(contents) => Ok(Self {
                name: file_name(&path),
                text: Rope::from_str(&contents),
                path: Some(path),
                point: 0,
                modified: false,
                goal_column: None,
            }),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self {
                name: file_name(&path),
                text: Rope::new(),
                path: Some(path),
                point: 0,
                modified: false,
                goal_column: None,
            }),
            Err(error) => Err(error),
        }
    }

    /// Returns the display name assigned by the buffer list.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns the associated file path, if this is a file buffer.
    pub fn file_path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub(crate) fn set_name(&mut self, name: String) {
        self.name = name;
    }

    /// Inserts text at point and advances point by its character length.
    pub fn insert_str(&mut self, value: &str) {
        self.reset_goal_column();
        if value.is_empty() {
            return;
        }
        self.text.insert(self.point, value);
        self.point += value.chars().count();
        self.modified = true;
    }

    /// Inserts a line feed at point.
    pub fn newline(&mut self) {
        self.insert_str("\n");
    }

    /// Removes the character before point, if one exists.
    pub fn delete_backward(&mut self) {
        self.reset_goal_column();
        if self.point == 0 {
            return;
        }
        self.text.remove(self.point - 1..self.point);
        self.point -= 1;
        self.modified = true;
    }

    /// Removes the character after point, if one exists.
    pub fn delete_forward(&mut self) {
        self.reset_goal_column();
        if self.point == self.text.len_chars() {
            return;
        }
        self.text.remove(self.point..self.point + 1);
        self.modified = true;
    }

    /// Moves one character forward, stopping at the end of the buffer.
    pub fn forward_char(&mut self) {
        self.reset_goal_column();
        if self.point < self.text.len_chars() {
            self.point += 1;
        }
    }

    /// Moves one character backward, stopping at the beginning of the buffer.
    pub fn backward_char(&mut self) {
        self.reset_goal_column();
        if self.point > 0 {
            self.point -= 1;
        }
    }

    /// Moves point to the beginning of its line.
    pub fn beginning_of_line(&mut self) {
        self.reset_goal_column();
        self.point = self.text.line_to_char(self.current_line());
    }

    /// Moves point to the end of its line, before its line feed if present.
    pub fn end_of_line(&mut self) {
        self.reset_goal_column();
        let line = self.current_line();
        self.point = self.line_end_char(line);
    }

    /// Moves down one line, retaining the Emacs temporary goal column.
    pub fn next_line(&mut self) {
        let line = self.current_line();
        let goal = self.goal_column.unwrap_or_else(|| self.current_column());
        self.goal_column = Some(goal);
        if line + 1 >= self.text.len_lines() {
            self.point = self.text.len_chars();
        } else {
            self.point = self.line_to_column(line + 1, goal);
        }
    }

    /// Moves up one line, retaining the Emacs temporary goal column.
    pub fn previous_line(&mut self) {
        let line = self.current_line();
        let goal = self.goal_column.unwrap_or_else(|| self.current_column());
        self.goal_column = Some(goal);
        if line == 0 {
            self.point = 0;
        } else {
            self.point = self.line_to_column(line - 1, goal);
        }
    }

    /// Returns the number of logical lines, including a final empty line.
    pub fn line_count(&self) -> usize {
        self.text.len_lines()
    }

    /// Returns line `index` without its trailing line feed, if it exists.
    pub fn line_text(&self, index: usize) -> Option<String> {
        if index >= self.text.len_lines() {
            return None;
        }
        let start = self.text.line_to_char(index);
        let end = self.line_end_char(index);
        Some(self.text.slice(start..end).chars().collect())
    }

    /// Returns point as its zero-based `(line, column)` character coordinates.
    pub fn point(&self) -> (usize, usize) {
        (self.current_line(), self.current_column())
    }

    /// Reports whether edits since opening or saving have changed the buffer.
    pub fn is_modified(&self) -> bool {
        self.modified
    }

    /// Atomically writes the buffer to its backing path.
    pub fn save(&mut self) -> io::Result<String> {
        let path = self.path.as_ref().ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "buffer has no associated file")
        })?;
        let absolute_path = absolute_path(path)?;
        let directory = absolute_path.parent().ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "file path has no parent directory")
        })?;
        let permissions = fs::metadata(&absolute_path).ok().map(|metadata| metadata.permissions());
        let temporary_path = temporary_path(directory);
        let mut temporary = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary_path)?;

        let result = (|| -> io::Result<()> {
            for chunk in self.text.chunks() {
                temporary.write_all(chunk.as_bytes())?;
            }
            temporary.sync_all()?;
            if let Some(permissions) = permissions {
                temporary.set_permissions(permissions)?;
            }
            fs::rename(&temporary_path, &absolute_path)?;
            fs::File::open(directory)?.sync_all()?;
            Ok(())
        })();

        if let Err(error) = result {
            let _ = fs::remove_file(&temporary_path);
            return Err(error);
        }

        self.modified = false;
        Ok(format!("Wrote {}", absolute_path.display()))
    }

    fn reset_goal_column(&mut self) {
        self.goal_column = None;
    }

    fn current_line(&self) -> usize {
        self.text.char_to_line(self.point)
    }

    fn current_column(&self) -> usize {
        self.point - self.text.line_to_char(self.current_line())
    }

    fn line_end_char(&self, line: usize) -> usize {
        let next_line_start = if line + 1 < self.text.len_lines() {
            self.text.line_to_char(line + 1)
        } else {
            self.text.len_chars()
        };
        if next_line_start > self.text.line_to_char(line)
            && self.text.char(next_line_start - 1) == '\n'
        {
            next_line_start - 1
        } else {
            next_line_start
        }
    }

    fn line_to_column(&self, line: usize, column: usize) -> usize {
        self.text.line_to_char(line) + column.min(self.line_end_char(line) - self.text.line_to_char(line))
    }
}

impl Default for Buffer {
    fn default() -> Self {
        Self::new()
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| path.display().to_string())
}

fn absolute_path(path: &Path) -> io::Result<PathBuf> {
    if path.is_absolute() {
        Ok(path.to_path_buf())
    } else {
        Ok(std::env::current_dir()?.join(path))
    }
}

fn temporary_path(directory: &Path) -> PathBuf {
    let sequence = TEMPFILE_COUNTER.fetch_add(1, Ordering::Relaxed);
    directory.join(format!(".my-emacs-{}-{sequence}.tmp", std::process::id()))
}
