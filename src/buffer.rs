//! Rope-backed text buffer and file persistence (T3).

use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    collections::HashMap,
    sync::atomic::{AtomicU64, AtomicUsize, Ordering},
    time::SystemTime,
};

use ropey::Rope;

use crate::{invisible::{self, InvisibleRange}, syntax::{language_for_mode_name, language_for_path, mode_name_for_path, Language, Syntax}, undo::{Change, UndoHistory}};

/// The Ruby translation of Emacs 31's `initial-scratch-message`.
pub const INITIAL_SCRATCH_MESSAGE: &str = "# This buffer is for text that is not saved, and for Ruby evaluation.\n# To create a file, visit it with `\\[find-file]' and enter text in its buffer.\n\n";

static TEMPFILE_COUNTER: AtomicUsize = AtomicUsize::new(0);
static BUFFER_ID: AtomicU64 = AtomicU64::new(1);

/// Viewport-bounded tree-sitter indentation data for the renderer.  Columns are
/// two-cell block depths, never character offsets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct IndentBarLine {
    pub(crate) line: usize,
    pub(crate) levels: Vec<usize>,
    pub(crate) current: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct FileStamp { modified: SystemTime, size: u64 }

fn file_stamp(path: &Path) -> Option<FileStamp> {
    let metadata = fs::metadata(path).ok()?;
    Some(FileStamp { modified: metadata.modified().ok()?, size: metadata.len() })
}

/// Editable text, its optional backing file, and point as a character offset.
pub struct Buffer {
    /// Process-local identity for caches; unlike a name it cannot alias another buffer.
    id: u64,
    name: String,
    mode_name: String,
    read_only: bool,
    rejected_edit: bool,
    text: Rope,
    /// Monotonically changes whenever the text rope is mutated.
    revision: u64,
    path: Option<PathBuf>,
    /// Real target for a sudo-backed visiting buffer. `path` remains the TRAMP-like
    /// display identity so ordinary UI reports the recorded file name.
    sudo_target: Option<PathBuf>,
    /// Last file metadata observed by global auto-revert.  It is metadata-only until a change.
    file_stamp: Option<FileStamp>,
    /// Backups are made at most once for one visit, as in Emacs.
    backup_made: bool,
    backup_directory: Option<PathBuf>,
    undo_directory: Option<PathBuf>,
    point: usize,
    /// Emacs-style marker: it follows edits before it and stays before text inserted at it.
    mark: Option<usize>,
    active_region: bool,
    modified: bool,
    goal_column: Option<usize>,
    undo: UndoHistory,
    /// Emacs's buffer-local `default-directory`: where commands such as C-x C-f start.
    default_directory: Option<PathBuf>,
    /// Parser, edited alongside this rope and reparsed at command boundaries.
    syntax: Option<Syntax>,
    /// Only the editor-owned scratch delays parser construction until it is edited.
    lazy_ruby_syntax: bool,
    /// True while an editor command runs; edits are then collected into `pending_undo`.
    undo_recording: bool,
    /// Changes made by the running command, in order (one undo group when it finishes).
    pending_undo: Vec<Change>,
    /// Point when the running command started; restored by undoing its group.
    pending_undo_point: usize,
    /// Incremental marker updates consumed by the multiple-cursor dispatcher.
    cursor_edits: Vec<(usize, usize, usize)>, // (at, deleted chars, inserted chars)
    /// Emacs-style markers used by fake cursors. A marker at insertion stays
    /// before inserted text (the default `set-marker-insertion-type` is nil).
    markers: Vec<Option<usize>>,
    /// Reusable vacant marker slots. Marker ids are internal and are never exposed
    /// beyond a cursor's lifetime, so reusing a removed slot is safe.
    free_markers: Vec<usize>,
    /// Ruby buffer-local values encoded by the prelude. Scalar values use Ruby
    /// source (`inspect`) and opaque procs use a sentinel whose callable lives in
    /// the VM under this buffer's unique id. Dropping the buffer drops its keys.
    local_variables: HashMap<String, String>,
    /// Display-only source ranges. Text remains in the Rope for editing and saving.
    invisible: Vec<InvisibleRange>,
    /// org-modern is a buffer-local minor mode, off until its Org hook enables it.
    org_modern: bool,
}

impl Buffer {
    /// Creates an empty buffer that is not associated with a file.
    pub fn new() -> Self {
        Self {
            id: BUFFER_ID.fetch_add(1, Ordering::Relaxed),
            name: "*scratch*".into(),
            mode_name: "fundamental-mode".into(),
            read_only: false,
            rejected_edit: false,
            text: Rope::new(),
            revision: 0,
            path: None,
            sudo_target: None,
            file_stamp: None,
            backup_made: true,
            backup_directory: None,
            undo_directory: None,
            point: 0,
            mark: None,
            active_region: false,
            modified: false,
            goal_column: None,
            undo: UndoHistory::new(),
            default_directory: None,
            syntax: None,
            lazy_ruby_syntax: false,
            undo_recording: false,
            pending_undo: Vec::new(),
            pending_undo_point: 0,
            cursor_edits: Vec::new(),
            markers: Vec::new(),
            free_markers: Vec::new(),
            local_variables: HashMap::new(),
            invisible: Vec::new(),
            org_modern: false,
        }
    }

    /// Creates the editor-owned Ruby scratch buffer without marking its welcome text modified.
    pub fn scratch() -> Self {
        let text = Rope::from_str(INITIAL_SCRATCH_MESSAGE);
        Self {
            id: BUFFER_ID.fetch_add(1, Ordering::Relaxed),
            name: "*scratch*".into(), mode_name: "ruby-mode".into(), read_only: false, rejected_edit: false,
            text: text.clone(), revision: 0, path: None, sudo_target: None, file_stamp: None, backup_made: true, backup_directory: None, undo_directory: None,
            point: 0, mark: None, active_region: false, modified: false, goal_column: None,
            // Scratch is present for every file-backed editor too.  Defer its Ruby
            // parser until the first edit so opening files does not parse this banner.
            undo: UndoHistory::new(), default_directory: None, syntax: None, lazy_ruby_syntax: true,
            undo_recording: false, pending_undo: Vec::new(), pending_undo_point: 0, cursor_edits: Vec::new(),
            markers: Vec::new(), free_markers: Vec::new(), local_variables: HashMap::new(), invisible: Vec::new(), org_modern: false,
        }
    }

    /// Opens `path`, or creates an empty buffer associated with it when absent.
    /// The buffer's `default-directory` (None for buffers created outside any directory).
    pub fn default_directory(&self) -> Option<&Path> { self.default_directory.as_deref() }

    /// Sets the buffer's `default-directory` (dired, inheritance on creation, `M-x cd`).
    pub fn set_default_directory(&mut self, directory: Option<PathBuf>) { self.default_directory = directory; }

    pub fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        let path = path.as_ref().to_path_buf();
        let default_directory = absolute_parent(&path);
        match fs::read_to_string(&path) {
            Ok(contents) => {
                let text = Rope::from_str(&contents);
                Ok(Self {
                id: BUFFER_ID.fetch_add(1, Ordering::Relaxed),
                name: file_name(&path),
                mode_name: mode_name_for_path(&path).unwrap_or("fundamental-mode").into(),
                read_only: false,
                rejected_edit: false,
                syntax: language_for_path(&path).map(|language| Syntax::new(language, &text)),
                lazy_ruby_syntax: false,
                text,
                revision: 0,
                invisible: Vec::new(),
                org_modern: false,
                file_stamp: file_stamp(&path),
                path: Some(path),
                sudo_target: None,
                backup_made: false,
                backup_directory: None,
                undo_directory: None,
                point: 0,
                mark: None,
                active_region: false,
                modified: false,
                goal_column: None,
                undo: UndoHistory::new(),
                default_directory: default_directory.clone(),
                undo_recording: false,
                pending_undo: Vec::new(),
                pending_undo_point: 0,
                cursor_edits: Vec::new(),
                markers: Vec::new(),
                free_markers: Vec::new(),
                local_variables: HashMap::new(),
            })
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let text = Rope::new();
                Ok(Self {
                id: BUFFER_ID.fetch_add(1, Ordering::Relaxed),
                name: file_name(&path),
                mode_name: mode_name_for_path(&path).unwrap_or("fundamental-mode").into(),
                read_only: false,
                rejected_edit: false,
                syntax: language_for_path(&path).map(|language| Syntax::new(language, &text)),
                lazy_ruby_syntax: false,
                text,
                revision: 0,
                invisible: Vec::new(),
                org_modern: false,
                file_stamp: None,
                path: Some(path),
                sudo_target: None,
                backup_made: true,
                backup_directory: None,
                undo_directory: None,
                point: 0,
                mark: None,
                active_region: false,
                modified: false,
                goal_column: None,
                undo: UndoHistory::new(),
                default_directory: default_directory.clone(),
                undo_recording: false,
                pending_undo: Vec::new(),
                pending_undo_point: 0,
                cursor_edits: Vec::new(),
                markers: Vec::new(),
                free_markers: Vec::new(),
                local_variables: HashMap::new(),
            })
            }
            Err(error) => Err(error),
        }
    }

    /// Process-local identity used to key derived caches and opaque Ruby procs.
    pub fn id(&self) -> u64 { self.id }

    /// Returns this buffer's prelude-encoded Ruby-local value, if it has one.
    pub(crate) fn local_variable(&self, name: &str) -> Option<&str> { self.local_variables.get(name).map(String::as_str) }

    /// Stores a prelude-encoded Ruby-local value with this buffer's lifetime.
    pub(crate) fn set_local_variable(&mut self, name: String, value: String) { self.local_variables.insert(name, value); }

    /// Returns the display name assigned by the buffer list.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns the associated file path, if this is a file buffer.
    pub fn file_path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// The actual privileged target, if this is a sudo-backed buffer.
    pub(crate) fn sudo_target(&self) -> Option<&Path> { self.sudo_target.as_deref() }

    /// Builds a sudo-backed visiting buffer without attempting an unprivileged read.
    pub(crate) fn open_sudo(target: PathBuf, contents: String) -> Self {
        let text = Rope::from_str(&contents);
        let displayed = PathBuf::from(format!("/sudo:root@localhost:{}", target.display()));
        Self {
            id: BUFFER_ID.fetch_add(1, Ordering::Relaxed),
            name: file_name(&target), mode_name: mode_name_for_path(&target).unwrap_or("fundamental-mode").into(),
            read_only: false, rejected_edit: false, text: text.clone(), revision: 0,
            path: Some(displayed), sudo_target: Some(target.clone()), file_stamp: None,
            backup_made: true, backup_directory: None, undo_directory: None, point: 0, mark: None,
            active_region: false, modified: false, goal_column: None, undo: UndoHistory::new(),
            default_directory: absolute_parent(&target), syntax: language_for_path(&target).map(|language| Syntax::new(language, &text)),
            lazy_ruby_syntax: false, undo_recording: false, pending_undo: Vec::new(), pending_undo_point: 0,
            cursor_edits: Vec::new(), markers: Vec::new(), free_markers: Vec::new(), local_variables: HashMap::new(), invisible: Vec::new(), org_modern: false,
        }
    }

    /// Marks a successfully helper-written sudo buffer clean without using its
    /// synthetic TRAMP display path for filesystem metadata.
    pub(crate) fn mark_sudo_saved(&mut self) { self.modified = false; }

    /// Returns this buffer's major-mode name.
    pub fn mode_name(&self) -> &str { &self.mode_name }

    /// Sets this buffer's major-mode name. Its parser is created on the first syntax-aware command.
    pub fn set_mode_name(&mut self, mode_name: impl Into<String>) {
        self.mode_name = mode_name.into();
        self.syntax = None;
        self.refresh_org_invisibility();
    }

    /// Recomputes Org's display-only link markup after fontification or mode setup.
    pub fn refresh_org_invisibility(&mut self) {
        let folds = std::mem::take(&mut self.invisible).into_iter().filter(|range| range.ellipsis.is_some()).collect::<Vec<_>>();
        self.invisible = if self.mode_name == "org-mode" {
            let mut ranges = crate::org::invisible_ranges(&self.text);
            if self.org_modern { ranges.extend(crate::org_modern::ranges_in_lines(&self.text, 0, self.text.len_lines())); }
            ranges
        } else { Vec::new() };
        self.invisible.extend(folds);
        self.invisible.sort_by_key(|range| range.start);
    }

    /// Enables or disables this buffer's org-modern minor mode and refreshes its display.
    pub fn set_org_modern(&mut self, enabled: bool) {
        self.org_modern = enabled;
        self.refresh_org_invisibility();
    }

    pub fn org_modern(&self) -> bool { self.org_modern }

    pub(crate) fn org_cycle(&mut self) -> Option<&'static str> {
        if self.mode_name != "org-mode" { return None; }
        self.refresh_org_invisibility();
        let (index, headings) = crate::org::heading_at(&self.text, self.point)?;
        let heading = headings[index];
        let direct = headings[index + 1..].iter().copied().take_while(|child| child.start < heading.subtree_end).filter(|child| child.level == heading.level + 1).collect::<Vec<_>>();
        let folded = self.invisible.iter().any(|range| range.ellipsis.is_some() && range.start == heading.end && range.end == heading.subtree_end);
        let children = !folded && !direct.is_empty() && direct.iter().all(|child| self.invisible.iter().any(|range| range.ellipsis.is_some() && range.start == child.end && range.end == child.subtree_end));
        let mut folds = self.invisible.iter().filter(|range| range.ellipsis.is_some() && (range.end <= heading.end || range.start >= heading.subtree_end)).cloned().collect::<Vec<_>>();
        let message = if folded {
            folds.extend(direct.iter().filter_map(|child| crate::org::fold(child.end, child.subtree_end)));
            "CHILDREN"
        } else if children { "SUBTREE" } else {
            folds.extend(crate::org::fold(heading.end, heading.subtree_end));
            "FOLDED"
        };
        self.replace_org_folds(folds);
        Some(message)
    }

    pub(crate) fn org_global_cycle(&mut self, phase: usize) -> &'static str {
        let headings = crate::org::headings(&self.text);
        let mut folds = Vec::new();
        let message = match phase % 3 {
            0 => { folds.extend(headings.iter().filter(|heading| heading.level == 1).filter_map(|heading| crate::org::fold(heading.end, heading.subtree_end))); "OVERVIEW" }
            1 => {
                for (index, heading) in headings.iter().enumerate() {
                    let next = headings.get(index + 1).map_or(self.text.len_chars(), |next| next.start);
                    folds.extend(crate::org::fold(heading.end, next));
                }
                "CONTENTS...done"
            }
            _ => "SHOW ALL",
        };
        self.replace_org_folds(folds);
        message
    }

    fn replace_org_folds(&mut self, folds: Vec<InvisibleRange>) {
        self.invisible.retain(|range| range.ellipsis.is_none());
        self.invisible.extend(folds);
        self.invisible.sort_by_key(|range| range.start);
        if let Some(range) = self.invisible.iter().find(|range| range.ellipsis.is_some() && range.start < self.point && self.point < range.end) {
            self.point = self.text.line_to_char(self.text.char_to_line(range.start));
        }
    }

    /// Replaces this buffer's display-only ranges. Folding will use the optional ellipsis.
    pub fn set_invisible_ranges(&mut self, ranges: Vec<InvisibleRange>) {
        self.invisible = invisible::normalize(ranges, self.text.len_chars());
    }

    pub fn invisible_ranges(&self) -> &[InvisibleRange] { &self.invisible }

    /// Materializes one logical line with invisible source characters omitted.
    pub fn visible_line_text(&self, index: usize) -> Option<String> {
        let start = self.line_start(index)?;
        let end = self.line_end_char(index);
        if self.org_modern { Some(invisible::display_line(&self.text, &self.invisible, start, end).text) } else { Some(self.display_text(start, end)) }
    }

    /// Returns the display projection for a source interval, for renderer tests and embedding.
    pub fn display_text(&self, start: usize, end: usize) -> String {
        if self.invisible.is_empty() { (start..end).map(|source| self.text.char(source)).collect() }
        else if self.org_modern { invisible::display_range(&self.text, &self.invisible, start, end).text }
        else { (start..end).filter(|source| !self.is_invisible(*source)).map(|source| self.text.char(source)).collect() }
    }

    /// Projects a source range and returns the source boundary for each drawn
    /// scalar plus the true source end. Plain buffers retain the identity path.
    pub(crate) fn visible_projection(&self, start: usize, end: usize) -> Option<crate::invisible::DisplayLine> {
        (!self.invisible.is_empty()).then(|| invisible::display_line(&self.text, &self.invisible, start, end))
    }

    pub(crate) fn display_line(&self, line: usize) -> Option<crate::invisible::DisplayLine> {
        self.visible_projection(self.line_start(line)?, self.line_end_char(line))
    }

    fn is_invisible(&self, index: usize) -> bool { invisible::invisible_at(&self.invisible, index) }

    fn adjust_point_forward(&mut self) {
        if let Some(range) = self.invisible.iter().find(|range| range.start < self.point && self.point < range.end) { self.point = range.end; }
    }

    fn adjust_point_backward(&mut self) {
        if let Some(range) = self.invisible.iter().find(|range| range.start < self.point && self.point < range.end) { self.point = range.start; }
    }

    /// Command-loop point adjustment: source edits and broad motions may land
    /// in display-only markup, so select the boundary in their motion direction.
    pub(crate) fn normalize_point_after_command(&mut self, before: usize) {
        if self.invisible.is_empty() { return; }
        if self.point > before { self.adjust_point_forward(); }
        else if self.point < before { self.adjust_point_backward(); }
        else if let Some(range) = self.invisible.iter().find(|range| range.start < self.point && self.point < range.end) {
            self.point = if self.point - range.start <= range.end - self.point { range.start } else { range.end };
        }
    }

    /// Returns whether this buffer rejects text modifications.
    pub fn is_read_only(&self) -> bool { self.read_only }

    /// Sets whether this buffer rejects text modifications.
    pub fn set_read_only(&mut self, read_only: bool) { self.read_only = read_only; }

    pub(crate) fn set_name(&mut self, name: String) {
        self.name = name;
    }

    /// Makes this buffer visit `path`, updating its display name and directory.
    pub(crate) fn set_visited_file_name(&mut self, path: PathBuf) {
        self.name = file_name(&path);
        self.default_directory = absolute_parent(&path);
        self.backup_made = !path.exists();
        self.file_stamp = file_stamp(&path);
        self.path = Some(path);
        self.sudo_target = None;
    }

    /// Configures the directory where Emacs-style backups are stored.
    pub(crate) fn set_backup_directory(&mut self, directory: Option<PathBuf>) { self.backup_directory = directory; }

    /// Configures versioned undo persistence and restores matching saved history.
    pub(crate) fn set_undo_directory(&mut self, directory: Option<PathBuf>) {
        self.undo_directory = directory;
        if !self.modified
            && let Some(path) = self.path.as_deref()
            && let Ok(path) = absolute_path(path)
            && let Some(history) = crate::undo_persist::load(self.undo_directory.as_deref(), &path, &self.contents())
        { self.undo = history; }
    }

    /// Inserts text at point and advances point by its character length.
    pub fn insert_str(&mut self, value: &str) {
        if !self.writable() { return; }
        self.reset_goal_column();
        if value.is_empty() {
            return;
        }
        let length = value.chars().count();
        self.ensure_ruby_syntax();
        self.note_undo(Change::Insert { at: self.point, text: value.to_owned() });
        self.cursor_edits.push((self.point, 0, length));
        self.adjust_mark_for_insert(self.point, length);
        self.adjust_markers_for_insert(self.point, length);
        invisible::adjust_insert(&mut self.invisible, self.point, length);
        if let Some(syntax) = &mut self.syntax { syntax.insert(&self.text, self.point, value); }
        self.text.insert(self.point, value);
        self.revision = self.revision.wrapping_add(1);
        if !self.undo_recording { self.reparse_syntax(); }
        self.point += length;
        self.modified = true;
        self.refresh_org_invisibility_near(self.point.saturating_sub(length), length);
    }

    /// Inserts a line feed at point, removing horizontal indentation whitespace immediately before it.
    pub fn newline(&mut self) {
        if !self.writable() { return; }
        // Org's folded heading boundary has rear-stickiness: RET creates its
        // visible line after the hidden subtree, not at its concealed start.
        if let Some(range) = self.invisible.iter().find(|range| range.ellipsis.is_some() && range.start == self.point) { self.point = range.end; }
        let line_start = self.text.line_to_char(self.current_line());
        let mut whitespace_start = self.point;
        while whitespace_start > line_start && matches!(self.text.char(whitespace_start - 1), ' ' | '\t') {
            whitespace_start -= 1;
        }
        if whitespace_start != self.point {
            self.remove_chars(whitespace_start..self.point);
            self.point = whitespace_start;
        }
        self.insert_str("\n");
        self.reparse_syntax();
        let line = self.current_line();
        let indentation = self.indentation_for_line(line)
            .unwrap_or_else(|| line.checked_sub(1).map(|previous| self.leading_indentation(previous)).unwrap_or(0));
        self.set_line_indentation(line, indentation);
    }

    /// Indents the current line as `indent-for-tab-command`, using spaces only.
    pub fn indent_for_tab(&mut self) {
        if !self.writable() { return; }
        let line = self.current_line();
        // In Fundamental mode, Emacs's `indent-for-tab-command` advances the
        // existing indentation by tab-width; syntax modes use their block depth.
        let indentation = if self.mode_name == "makefile-gmake-mode" {
            self.leading_indentation(line) + 1
        } else {
            self.indentation_for_line(line).unwrap_or_else(|| self.leading_indentation(line) + 2)
        };
        self.set_line_indentation(line, indentation);
    }

    /// Indents the active region, or the whole buffer when invoked noninteractively.
    pub fn indent_region(&mut self) {
        if !self.writable() { return; }
        let (start, end) = self.region().map(|(start, end)| (start.0, end.0)).unwrap_or((0, self.text.len_lines().saturating_sub(1)));
        for line in start..=end {
            let indentation = if self.mode_name == "makefile-gmake-mode" { self.leading_indentation(line) }
                else { self.indentation_for_line(line).unwrap_or(0) };
            self.set_line_indentation(line, indentation);
        }
    }

    /// Removes the character before point, if one exists.
    pub fn delete_backward(&mut self) {
        if !self.writable() { return; }
        self.reset_goal_column();
        if self.point == 0 {
            return;
        }
        self.remove_chars(self.point - 1..self.point);
        self.point -= 1;
    }

    /// Removes the character after point, if one exists.
    pub fn delete_forward(&mut self) {
        if !self.writable() { return; }
        self.reset_goal_column();
        if self.point == self.text.len_chars() {
            return;
        }
        self.remove_chars(self.point..self.point + 1);
    }

    /// Moves one character forward, stopping at the end of the buffer.
    pub fn forward_char(&mut self) {
        self.reset_goal_column();
        if self.point < self.text.len_chars() {
            self.point += 1;
            self.adjust_point_forward();
        }
    }

    /// Moves one character backward, stopping at the beginning of the buffer.
    pub fn backward_char(&mut self) {
        self.reset_goal_column();
        if self.point > 0 {
            self.point -= 1;
            self.adjust_point_backward();
        }
    }

    /// Moves over one Emacs word: punctuation is skipped, then word characters.
    pub fn forward_word(&mut self) {
        self.reset_goal_column();
        while self.point < self.text.len_chars() && !self.text.char(self.point).is_alphanumeric() { self.point += 1; }
        while self.point < self.text.len_chars() && self.text.char(self.point).is_alphanumeric() { self.point += 1; }
    }

    /// Moves to the start of the preceding Emacs word.
    pub fn backward_word(&mut self) {
        self.reset_goal_column();
        while self.point > 0 && !self.text.char(self.point - 1).is_alphanumeric() { self.point -= 1; }
        while self.point > 0 && self.text.char(self.point - 1).is_alphanumeric() { self.point -= 1; }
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
        self.adjust_point_backward();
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
            self.adjust_point_forward();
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
            self.adjust_point_forward();
        }
    }

    /// Returns the number of logical lines, including a final empty line.
    pub fn line_count(&self) -> usize {
        self.text.len_lines()
    }

    /// Returns the zero-based line containing `char_index`.
    pub fn line_index_at(&self, char_index: usize) -> Result<usize, String> {
        if char_index > self.text.len_chars() { return Err(format!("position {char_index} is beyond buffer end")); }
        Ok(self.text.char_to_line(char_index))
    }

    /// Returns the character offset at the start of line `index`.
    pub fn line_start(&self, index: usize) -> Option<usize> {
        (index < self.text.len_lines()).then(|| self.text.line_to_char(index))
    }

    /// Returns the character offset after line `index`, including its newline.
    pub fn line_after(&self, index: usize) -> Option<usize> {
        if index >= self.text.len_lines() { None }
        else if index + 1 < self.text.len_lines() { Some(self.text.line_to_char(index + 1)) }
        else { Some(self.text.len_chars()) }
    }

    /// Returns the Unicode-scalar length of line `index`, excluding its trailing line feed.
    /// This is rope metadata and never materializes the line.
    pub fn line_char_len(&self, index: usize) -> Option<usize> {
        (index < self.text.len_lines()).then(|| self.line_end_char(index) - self.text.line_to_char(index))
    }

    /// Copies a bounded Unicode-scalar range of one logical line, excluding its
    /// trailing line feed.  The returned length is the complete line length,
    /// so callers can request a viewport slice without first copying a minified
    /// line.  `range` must be within the line's scalar boundaries.
    pub fn line_slice(&self, index: usize, range: std::ops::Range<usize>) -> Option<(String, usize)> {
        let length = self.line_char_len(index)?;
        if range.start > range.end || range.end > length { return None; }
        let start = self.text.line_to_char(index);
        Some((self.text.slice(start + range.start..start + range.end).chars().collect(), length))
    }

    /// Returns line `index` without its trailing line feed, if it exists.
    pub fn line_text(&self, index: usize) -> Option<String> {
        let length = self.line_char_len(index)?;
        self.line_slice(index, 0..length).map(|(text, _)| text)
    }

    /// Returns point as its zero-based `(line, column)` character coordinates.
    pub fn point(&self) -> (usize, usize) {
        (self.current_line(), self.current_column())
    }

    /// Returns point as a zero-based character offset.
    pub fn point_char_index(&self) -> usize { self.point }

    /// Read-only rope access for point-local render queries that must not copy a buffer.
    pub(crate) fn rope(&self) -> &Rope { &self.text }

    /// Moves point to `char_index`, rejecting offsets beyond the buffer contents.
    pub fn set_point(&mut self, char_index: usize) -> Result<(), String> {
        if char_index > self.text.len_chars() { return Err(format!("point {char_index} is beyond buffer end")); }
        self.point = char_index;
        self.reset_goal_column();
        Ok(())
    }

    /// Returns the active mark as a zero-based character offset.
    pub fn active_mark_char_index(&self) -> Option<usize> { self.active_region.then_some(self.mark).flatten() }

    /// Returns the mark whether or not its region is active.
    pub fn mark_char_index(&self) -> Option<usize> { self.mark }

    /// True when the mark delimits an active region.
    pub fn region_active(&self) -> bool { self.active_region }

    /// Returns the complete buffer contents.
    pub fn contents(&self) -> String { self.text.chars().collect() }

    /// Revision of the text contents, for invalidating derived layout caches.
    pub fn revision(&self) -> u64 { self.revision }

    /// Returns one character without materializing the surrounding rope text.
    pub fn char_at(&self, index: usize) -> Option<char> {
        (index < self.text.len_chars()).then(|| self.text.char(index))
    }

    /// Returns standard Tree-sitter capture spans for `[start_line, end_line)`.
    /// Columns are rope character columns. Overlaps use the innermost capture, then
    /// the last query pattern/capture when spans have equal specificity.
    pub fn highlights(&self, start_line: usize, end_line: usize) -> Vec<(usize, usize, usize, String)> {
        if self.mode_name == "ledger-mode" { return crate::syntax::comment_string_highlights(&self.text, start_line, end_line, ';'); }
        if self.mode_name == "org-mode" {
            let mut spans = crate::org::highlights(&self.text, start_line, end_line);
            if self.org_modern { spans.extend(crate::org_modern::highlights(&self.text, start_line, end_line)); }
            return spans;
        }
        if matches!(self.mode_name.as_str(), "dockerfile-ts-mode" | "dockerfile-ts-mode-maybe") {
            return crate::syntax::comment_string_highlights(&self.text, start_line, end_line, '#');
        }
        self.syntax.as_ref().map_or_else(Vec::new, |syntax| syntax.highlights(&self.text, start_line, end_line))
    }

    /// Returns only the requested viewport's indentation-guide data.  Buffers
    /// without a Tree-sitter language (Magit, Dired, minibuffers, plain text)
    /// intentionally return no guides.
    pub(crate) fn indent_bar_lines(&self, start_line: usize, end_line: usize, point: usize) -> Vec<IndentBarLine> {
        self.syntax.as_ref().map_or_else(Vec::new, |syntax| syntax.indent_bar_levels(&self.text, start_line, end_line, point).into_iter().map(|(line, levels, current)| IndentBarLine { line, levels, current }).collect())
    }

    /// Tree-sitter expansion candidates for a Rope character range, if this
    /// buffer has a grammar.  Syntax owns every byte-to-character conversion.
    pub(crate) fn syntax_expansion_candidates(&self, start: usize, end: usize) -> Option<Vec<(usize, usize)>> {
        self.syntax.as_ref().map(|syntax| syntax.expansion_candidates(&self.text, start, end))
    }

    /// The Ruby program child surrounding point, including its top-level delimiters.
    pub(crate) fn top_level_syntax_range(&self) -> Option<(usize, usize)> {
        self.syntax.as_ref()?.top_level_range(&self.text, self.point)
    }

    /// Tree-sitter imenu entries from this buffer's maintained syntax tree.
    pub(crate) fn syntax_imenu_entries(&self) -> Vec<(String, usize)> {
        self.syntax.as_ref().map_or_else(Vec::new, |syntax| syntax.imenu_entries(&self.text))
    }

    /// The indentation-free, trailing-whitespace-free line span containing a
    /// range, provided it stays on one physical statement line.
    pub(crate) fn statement_line_candidate(&self, start: usize, end: usize) -> Option<(usize, usize)> {
        let first_line = self.text.char_to_line(start);
        let last_line = self.text.char_to_line(end);
        (first_line == last_line).then(|| {
            let mut line_start = self.text.line_to_char(first_line);
            let mut line_end = self.line_end_char(first_line);
            while line_start < line_end && self.text.char(line_start).is_whitespace() { line_start += 1; }
            while line_end > line_start && self.text.char(line_end - 1).is_whitespace() { line_end -= 1; }
            (line_start, line_end)
        })
    }

    /// Returns the number of characters in the buffer without materializing it.
    pub fn size(&self) -> usize { self.text.len_chars() }

    /// Returns the beginning of the line containing `char_index`.
    pub fn line_beginning_at(&self, char_index: usize) -> Result<usize, String> {
        if char_index > self.text.len_chars() { return Err(format!("position {char_index} is beyond buffer end")); }
        Ok(self.text.line_to_char(self.text.char_to_line(char_index)))
    }

    /// Returns the end of the line containing `char_index`, before its newline.
    pub fn line_end_at(&self, char_index: usize) -> Result<usize, String> {
        if char_index > self.text.len_chars() { return Err(format!("position {char_index} is beyond buffer end")); }
        Ok(self.line_end_char(self.text.char_to_line(char_index)))
    }

    /// Moves point to `column` on its current line, clamping at its end.
    pub fn move_to_column(&mut self, column: usize) {
        self.reset_goal_column();
        self.point = self.line_to_column(self.current_line(), column);
    }

    /// Moves point by `count` lines, retaining its current column when possible.
    pub fn forward_line(&mut self, count: isize) {
        let column = self.current_column();
        let line = self.current_line();
        let target = if count.is_negative() {
            line.saturating_sub(count.unsigned_abs())
        } else {
            line.saturating_add(count as usize).min(self.text.len_lines().saturating_sub(1))
        };
        self.point = self.line_to_column(target, column);
        self.reset_goal_column();
    }

    /// Copies only the requested character range from the rope.
    pub fn substring(&self, start: usize, end: usize) -> Result<String, String> {
        if start > end || end > self.text.len_chars() { return Err(format!("invalid buffer range {start}..{end}")); }
        Ok(self.text.slice(start..end).chars().collect())
    }

    /// Deletes a character range and leaves point at its beginning.
    pub fn delete_range(&mut self, start: usize, end: usize) -> Result<(), String> {
        if start > end || end > self.text.len_chars() { return Err(format!("invalid buffer range {start}..{end}")); }
        if !self.writable() { return Ok(()); }
        self.reset_goal_column();
        self.remove_chars(start..end);
        self.point = start;
        Ok(())
    }

    /// Sets mark at point and activates the region.
    pub fn set_mark(&mut self) { self.mark = Some(self.point); self.active_region = true; }

    /// Pushes the current point as the mark without activating a region, as
    /// `push-mark` does in a buffer using Transient Mark mode.
    pub fn push_mark(&mut self) { self.mark = Some(self.point); self.active_region = false; }

    /// Sets mark at `char_index` and activates the region.
    pub fn set_mark_at(&mut self, char_index: usize) -> Result<(), String> {
        if char_index > self.text.len_chars() { return Err(format!("mark {char_index} is beyond buffer end")); }
        self.mark = Some(char_index);
        self.active_region = true;
        Ok(())
    }

    /// Returns mark coordinates, if a mark exists.
    pub fn mark(&self) -> Option<(usize, usize)> { self.mark.and_then(|mark| self.position(mark).ok()) }

    /// Returns the active region in sorted `(start, end)` coordinates.
    pub fn region(&self) -> Option<((usize, usize), (usize, usize))> {
        let mark = self.mark?;
        self.active_region.then(|| (self.position(mark.min(self.point)).expect("mark and point are valid"), self.position(mark.max(self.point)).expect("mark and point are valid")))
    }

    /// Deactivates the region without removing the mark.
    pub fn deactivate_mark(&mut self) { self.active_region = false; }

    /// Removes the mark after an ordinary mouse click, matching the recorded Emacs state.
    pub fn clear_mark(&mut self) { self.mark = None; self.active_region = false; }

    /// Returns the active region's text without changing the buffer.
    pub fn region_text(&self) -> Option<String> {
        let mark = self.mark?;
        self.active_region.then(|| self.text.slice(mark.min(self.point)..mark.max(self.point)).chars().collect())
    }

    /// Exchanges point and mark and activates the region.
    pub fn exchange_point_and_mark(&mut self) {
        if let Some(mark) = self.mark { self.mark = Some(self.point); self.point = mark; self.active_region = true; }
    }

    /// Deletes the active region, returning its text. The mark remains adjusted.
    pub fn delete_region(&mut self) -> Option<String> {
        let mark = self.mark?;
        if !self.active_region { return None; }
        if !self.writable() { return None; }
        let start = mark.min(self.point);
        let end = mark.max(self.point);
        let deleted = self.text.slice(start..end).chars().collect();
        self.remove_chars(start..end);
        self.point = start;
        Some(deleted)
    }

    /// Deletes from point to the end of the line, or its following newline at EOL.
    pub fn kill_line(&mut self) -> Result<String, String> {
        if !self.writable() { return Ok(String::new()); }
        let line_end = self.line_end_char(self.current_line());
        let end = if self.point == line_end && line_end < self.text.len_chars() { line_end + 1 } else { line_end };
        if end == self.point { return Err("End of buffer".into()); }
        let deleted = self.text.slice(self.point..end).chars().collect();
        self.remove_chars(self.point..end);
        Ok(deleted)
    }

    /// Deletes the line containing point, including its line feed when present.
    pub fn kill_whole_line(&mut self) -> String {
        if !self.writable() { return String::new(); }
        let line = self.current_line();
        let start = self.text.line_to_char(line);
        let end = if line + 1 < self.text.len_lines() { self.text.line_to_char(line + 1) } else { self.text.len_chars() };
        let deleted = self.text.slice(start..end).chars().collect();
        self.remove_chars(start..end);
        self.point = start;
        deleted
    }

    /// Starts collecting the edits of one editor command. Edits made outside a command
    /// (e.g. building a buffer in tests or on load) are not part of undo history.
    pub fn begin_undo_group(&mut self) {
        self.rejected_edit = false;
        self.cursor_edits.clear();
        self.undo_recording = true;
        self.pending_undo.clear();
        self.pending_undo_point = self.point;
    }

    /// Ends the running command: its edits, if any, become one undo group.
    /// Cost is proportional to the edited text, never to the buffer size.
    pub fn finish_undo_group(&mut self, amalgamate: bool) -> bool {
        self.undo_recording = false;
        if !self.pending_undo.is_empty() {
            let changes = std::mem::take(&mut self.pending_undo);
            self.undo.record(changes, self.pending_undo_point, amalgamate);
        }
        self.reparse_syntax();
        self.rejected_edit
    }

    fn note_undo(&mut self, change: Change) {
        if self.undo_recording {
            self.pending_undo.push(change);
        }
    }

    /// Reverts the most recent command group, preserving branches for redo.
    pub fn undo(&mut self) -> Result<(), String> {
        if !self.writable() { return Ok(()); }
        let (changes, point) = self.undo.undo()?;
        for change in changes.iter().rev() { self.apply_change(change, true); }
        self.point = point;
        self.deactivate_mark();
        Ok(())
    }

    /// Reverts only the final recorded change, retaining the current point.  This supports
    /// multiple-cursors' fake-cursor undo hooks, which surround each mirrored command.
    pub(crate) fn undo_last_change(&mut self) -> Result<(), String> {
        if !self.writable() { return Ok(()); }
        let change = self.undo.undo_last_change()?;
        self.apply_change(&change, true);
        self.deactivate_mark();
        Ok(())
    }

    /// Reapplies the latest branch below the current undo node.
    pub(crate) fn redo(&mut self) -> Result<(), String> {
        if !self.writable() { return Ok(()); }
        self.redo_undo_child(self.undo.preferred_child()?)
    }

    /// Undo-tree navigation used by the visualizer.  These retain the ordinary
    /// undo/redo application path so syntax, marks, markers and point cannot
    /// drift from command-loop undo.
    pub(crate) fn undo_tree_current_node(&self) -> usize { self.undo.current() }
    pub(crate) fn undo_tree_nodes(&self) -> &crate::undo::UndoHistory { &self.undo }
    pub(crate) fn undo_tree_parent(&mut self) -> Result<(), String> { self.undo() }
    pub(crate) fn undo_tree_child(&mut self) -> Result<(), String> { self.redo() }
    pub(crate) fn undo_tree_select_sibling(&mut self, direction: isize) -> bool { self.undo.select_sibling(direction) }
    pub(crate) fn undo_tree_restore(&mut self, target: usize) -> Result<(), String> {
        if target >= self.undo.nodes.len() { return Err("Unknown undo-tree node".into()); }
        let mut target_path = vec![target];
        while let Some(parent) = self.undo.parent(*target_path.last().expect("path has target")) { target_path.push(parent); }
        let mut current_path = vec![self.undo.current()];
        while let Some(parent) = self.undo.parent(*current_path.last().expect("path has current")) { current_path.push(parent); }
        let common = current_path.iter().copied().find(|node| target_path.contains(node)).expect("undo tree has root");
        while self.undo.current() != common { self.undo_tree_parent()?; }
        let mut downward = target_path.into_iter().take_while(|node| *node != common).collect::<Vec<_>>();
        downward.reverse();
        for child in downward {
            let index = self.undo.children(self.undo.current()).iter().position(|candidate| *candidate == child).ok_or_else(|| "Undo tree is disconnected".to_owned())?;
            self.redo_undo_child(index)?;
        }
        Ok(())
    }

    fn redo_undo_child(&mut self, index: usize) -> Result<(), String> {
        let (changes, point) = self.undo.redo_child(index)?;
        for change in &changes { self.apply_change(change, false); }
        self.point = point;
        self.deactivate_mark();
        Ok(())
    }

    /// Reports whether edits since opening or saving have changed the buffer.
    pub fn is_modified(&self) -> bool {
        self.modified
    }

    /// Whether the backing file's metadata differs from the version this buffer read or saved.
    /// Wgrep uses this supersession guard before changing an already-open file buffer.
    pub(crate) fn file_changed_since_read(&self) -> bool {
        self.path.as_deref().is_some_and(|path| file_stamp(path) != self.file_stamp)
    }

    /// Reverts an unmodified visiting buffer only after its metadata changed.
    /// The caller controls polling frequency, so this never blocks key handling.
    pub(crate) fn auto_revert_if_changed(&mut self) -> io::Result<bool> {
        let Some(path) = self.path.as_deref() else { return Ok(false); };
        let stamp = file_stamp(path);
        if stamp == self.file_stamp { return Ok(false); }
        self.file_stamp = stamp;
        if self.modified || self.file_stamp.is_none() { return Ok(false); }
        let contents = fs::read_to_string(path)?;
        let old = self.text.to_string();
        let point = crate::revert_diff::replacement_point(&old, &contents, self.point);
        let mark = self.mark.map(|mark| crate::revert_diff::replacement_mark(&old, &contents, mark));
        self.text = Rope::from_str(&contents);
        self.revision = self.revision.wrapping_add(1);
        self.point = point.min(self.text.len_chars());
        self.mark = mark.map(|mark| mark.min(self.text.len_chars()));
        self.syntax = language_for_path(path).map(|language| Syntax::new(language, &self.text));
        self.undo = UndoHistory::new();
        self.modified = false;
        self.refresh_org_invisibility();
        Ok(true)
    }

    /// Reverts this visiting buffer from disk, preserving point and mark where possible.
    pub(crate) fn revert_from_disk(&mut self) -> io::Result<()> {
        let Some(path) = self.path.as_deref() else { return Ok(()); };
        let contents = fs::read_to_string(path)?;
        let old = self.text.to_string();
        let point = crate::revert_diff::replacement_point(&old, &contents, self.point);
        let mark = self.mark.map(|mark| crate::revert_diff::replacement_mark(&old, &contents, mark));
        self.text = Rope::from_str(&contents);
        self.revision = self.revision.wrapping_add(1);
        self.point = point.min(self.text.len_chars());
        self.mark = mark.map(|mark| mark.min(self.text.len_chars()));
        self.syntax = language_for_path(path).map(|language| Syntax::new(language, &self.text));
        self.undo = UndoHistory::new();
        self.modified = false;
        self.file_stamp = file_stamp(path);
        self.refresh_org_invisibility();
        Ok(())
    }

    /// Atomically writes the buffer to its backing path.
    pub fn save(&mut self) -> io::Result<String> {
        let path = self.path.as_ref().ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "buffer has no associated file")
        })?;
        let absolute_path = absolute_path(path)?;
        let backup_warning = if self.backup_made || self.backup_directory.is_none() { None } else {
            let backup_directory = self.backup_directory.as_deref().expect("checked above");
            match crate::backup::create_or_fallback(&absolute_path, backup_directory) {
                Ok(true) => { self.backup_made = true; None }
                Ok(false) | Err(_) => Some(crate::backup::fallback_path(backup_directory)),
            }
        };
        // User L5: atomically replace the resolved target, preserving a visited symlink.
        let target = if absolute_path.exists() { fs::canonicalize(&absolute_path)? } else { absolute_path.clone() };
        let target_directory = target.parent().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "file path has no parent directory"))?;
        let permissions = fs::metadata(&target).ok().map(|metadata| metadata.permissions());
        let temporary_path = temporary_path(target_directory);
        let mut temporary = OpenOptions::new().write(true).create_new(true).open(&temporary_path)?;
        let result = (|| -> io::Result<()> {
            for chunk in self.text.chunks() { temporary.write_all(chunk.as_bytes())?; }
            temporary.sync_all()?;
            if let Some(permissions) = permissions { temporary.set_permissions(permissions)?; }
            fs::rename(&temporary_path, &target)?;
            fs::File::open(target_directory)?.sync_all()
        })();
        if let Err(error) = result { let _ = fs::remove_file(&temporary_path); return Err(error); }
        self.modified = false;
        self.file_stamp = file_stamp(&absolute_path);
        let _ = crate::undo_persist::save(self.undo_directory.as_deref(), &absolute_path, &self.contents(), &self.undo);
        Ok(backup_warning.map_or_else(|| format!("Wrote {}", absolute_path.display()), |path| format!("Cannot write backup file; backing up in {}", path.display())))
    }

    fn apply_change(&mut self, change: &Change, inverse: bool) {
        // Undo/redo replays history; it must never record itself.
        let recording = std::mem::replace(&mut self.undo_recording, false);
        match (change, inverse) {
            (Change::Insert { at, text }, false) | (Change::Delete { at, text }, true) => {
                let length = text.chars().count();
                self.adjust_mark_for_insert(*at, length);
                self.adjust_markers_for_insert(*at, length);
                invisible::adjust_insert(&mut self.invisible, *at, length);
                if let Some(syntax) = &mut self.syntax { syntax.insert(&self.text, *at, text); }
                self.text.insert(*at, text);
                self.revision = self.revision.wrapping_add(1);
                self.reparse_syntax();
            }
            (Change::Delete { at, text }, false) | (Change::Insert { at, text }, true) => {
                self.remove_chars(*at..*at + text.chars().count());
            }
        }
        self.modified = true;
        self.reset_goal_column();
        let (at, inserted) = match (change, inverse) {
            (Change::Insert { at, text }, false) | (Change::Delete { at, text }, true) => (*at, text.chars().count()),
            (Change::Insert { at, .. } | Change::Delete { at, .. }, _) => (*at, 0),
        };
        self.refresh_org_invisibility_near(at, inserted);
        self.undo_recording = recording;
    }

    /// Converts a character offset to zero-based `(line, column)` coordinates.
    /// Ropey resolves both operations logarithmically without copying the prefix.
    pub fn position(&self, offset: usize) -> Result<(usize, usize), String> {
        if offset > self.text.len_chars() { return Err(format!("position {offset} is beyond buffer end")); }
        let line = self.text.char_to_line(offset);
        Ok((line, offset - self.text.line_to_char(line)))
    }

    fn writable(&mut self) -> bool {
        if self.read_only {
            self.rejected_edit = true;
            false
        } else {
            true
        }
    }

    fn adjust_mark_for_insert(&mut self, at: usize, length: usize) {
        if let Some(mark) = &mut self.mark && *mark > at { *mark += length; }
    }


    /// Creates an Emacs-style marker at a Rope character offset.
    pub(crate) fn create_marker(&mut self, position: usize) -> usize {
        if let Some(id) = self.free_markers.pop() {
            self.markers[id] = Some(position);
            id
        } else {
            let id = self.markers.len();
            self.markers.push(Some(position));
            id
        }
    }

    /// Number of live multiple-cursor markers. Exposed for bounded-lifetime tests.
    pub fn live_marker_count(&self) -> usize { self.markers.len() - self.free_markers.len() }

    pub(crate) fn marker_position(&self, id: usize) -> Option<usize> {
        self.markers.get(id).copied().flatten()
    }

    pub(crate) fn set_marker(&mut self, id: usize, position: usize) {
        if let Some(slot) = self.markers.get_mut(id) { *slot = Some(position); }
    }

    pub(crate) fn remove_marker(&mut self, id: usize) {
        if let Some(slot @ Some(_)) = self.markers.get_mut(id) {
            *slot = None;
            self.free_markers.push(id);
        }
    }

    fn remove_chars(&mut self, range: std::ops::Range<usize>) {
        let start = range.start;
        let length = range.end - range.start;
        self.cursor_edits.push((start, length, 0));
        if self.undo_recording {
            let text = self.text.slice(range.clone()).to_string();
            self.note_undo(Change::Delete { at: start, text });
        }
        if let Some(mark) = &mut self.mark {
            if *mark >= range.end { *mark -= length; }
            else if *mark >= start { *mark = start; }
        }
        self.adjust_markers_for_delete(start, range.end);
        invisible::adjust_delete(&mut self.invisible, start, range.end);
        if let Some(syntax) = &mut self.syntax { syntax.delete(&self.text, start, range.end); }
        self.text.remove(range);
        self.revision = self.revision.wrapping_add(1);
        if !self.undo_recording { self.reparse_syntax(); }
        self.modified = true;
        self.refresh_org_invisibility_near(start, 0);
    }

    /// Rebuilds the edited physical line and one neighbor on each side.  Links
    /// are line-local, while neighbors cover newline insertion and deletion.
    fn refresh_org_invisibility_near(&mut self, at: usize, inserted: usize) {
        if self.mode_name != "org-mode" { return; }
        let end = at.saturating_add(inserted).min(self.text.len_chars());
        let first_line = self.text.char_to_line(at.min(self.text.len_chars())).saturating_sub(1);
        let last_line = self.text.char_to_line(end).saturating_add(2).min(self.text.len_lines());
        let first = self.text.line_to_char(first_line);
        let last = if last_line < self.text.len_lines() { self.text.line_to_char(last_line) } else { self.text.len_chars() };
        self.invisible.retain(|range| range.ellipsis.is_some() || range.end <= first || range.start >= last);
        self.invisible.extend(crate::org::invisible_ranges_in_lines(&self.text, first_line, last_line));
        if self.org_modern { self.invisible.extend(crate::org_modern::ranges_in_lines(&self.text, first_line, last_line)); }
        self.invisible.sort_by_key(|range| range.start);
    }

    fn adjust_markers_for_insert(&mut self, at: usize, length: usize) {
        for marker in self.markers.iter_mut().flatten() {
            if *marker > at { *marker += length; }
        }
    }

    fn adjust_markers_for_delete(&mut self, start: usize, end: usize) {
        let length = end - start;
        for marker in self.markers.iter_mut().flatten() {
            if *marker >= end { *marker -= length; }
            else if *marker >= start { *marker = start; }
        }
    }

    fn reparse_syntax(&mut self) {
        if let Some(syntax) = &mut self.syntax { syntax.reparse(&self.text); }
    }

    fn indentation_for_line(&mut self, line: usize) -> Option<usize> {
        if self.mode_name == "makefile-gmake-mode" { return None; }
        if self.syntax.is_none() {
            self.syntax = language_for_mode_name(&self.mode_name).map(|language| Syntax::new(language, &self.text));
        }
        self.syntax.as_ref().map(|syntax| syntax.indentation_for_line(&self.text, line))
    }

    fn leading_indentation(&self, line: usize) -> usize {
        let start = self.text.line_to_char(line);
        let end = self.line_end_char(line);
        (start..end).take_while(|index| matches!(self.text.char(*index), ' ' | '\t')).count()
    }

    fn set_line_indentation(&mut self, line: usize, indentation: usize) {
        let start = self.text.line_to_char(line);
        let old = self.leading_indentation(line);
        if old == indentation { return; }
        let point = self.point;
        let after_old = start + old;
        if old > 0 { self.remove_chars(start..after_old); }
        let prefix = if self.mode_name == "makefile-gmake-mode" { "\t".repeat(indentation) } else { " ".repeat(indentation) };
        let new_length = prefix.chars().count();
        self.point = start;
        self.insert_str(&prefix);
        self.point = if point < start { point }
            else if point == start { start + new_length }
            else if point < after_old { start + point.saturating_sub(start).min(new_length) }
            else { point - old + new_length };
    }

    /// Scratch's parser is intentionally lazy: every file editor owns scratch, and
    /// eagerly parsing its static banner delayed unrelated file polling at startup.
    fn ensure_ruby_syntax(&mut self) {
        if self.lazy_ruby_syntax && self.syntax.is_none() {
            self.syntax = Some(Syntax::new(Language::Ruby, &self.text));
            self.lazy_ruby_syntax = false;
        }
    }

    fn reset_goal_column(&mut self) {
        self.goal_column = None;
    }

    fn current_line(&self) -> usize {
        self.text.char_to_line(self.point)
    }

    /// Returns point's zero-based display column on its line, with two-column tabs.
    pub fn current_column(&self) -> usize {
        let start = self.text.line_to_char(self.current_line());
        if self.invisible.is_empty() {
            return (start..self.point).fold(0, |column, index| match self.text.char(index) { '\t' => (column / 2 + 1) * 2, _ => column + 1 });
        }
        (start..self.point).filter(|index| !self.is_invisible(*index)).fold(0, |column, index| match self.text.char(index) {
            '\t' => (column / 2 + 1) * 2,
            _ => column + 1,
        })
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
        let start = self.text.line_to_char(line);
        let end = self.line_end_char(line);
        let mut display_column = 0;
        if self.invisible.is_empty() {
            for index in start..end {
                let next = match self.text.char(index) { '\t' => (display_column / 2 + 1) * 2, _ => display_column + 1 };
                if next > column { return index; }
                display_column = next;
            }
        } else {
            for index in start..end {
                if self.is_invisible(index) { continue; }
                let next = match self.text.char(index) { '\t' => (display_column / 2 + 1) * 2, _ => display_column + 1 };
                if next > column { return index; }
                display_column = next;
            }
        }
        end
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
    directory.join(format!(".omashu-emacs-{}-{sequence}.tmp", std::process::id()))
}

/// The absolute directory containing `path`: a visited file's `default-directory`.
fn absolute_parent(path: &Path) -> Option<PathBuf> {
    let absolute = if path.is_absolute() { path.to_path_buf() } else { std::env::current_dir().ok()?.join(path) };
    absolute.parent().map(Path::to_path_buf)
}

#[cfg(test)]
mod tests {
    use super::Buffer;

    fn org_buffer(text: &str) -> Buffer {
        let mut buffer = Buffer::new();
        buffer.set_mode_name("org-mode");
        buffer.insert_str(text);
        buffer.refresh_org_invisibility();
        buffer
    }

    #[test]
    fn undo_restores_org_ranges_through_all_reinserted_lines() {
        let text = "head\n[[a][one]]\n[[b][two]]\n[[c][three]]\ntail\n";
        let mut buffer = org_buffer(text);
        buffer.begin_undo_group();
        buffer.delete_range(0, buffer.size()).unwrap();
        buffer.finish_undo_group(false);
        buffer.undo().unwrap();
        assert_eq!(buffer.contents(), text);
        assert_eq!(buffer.visible_line_text(1), Some("one".into()));
        assert_eq!(buffer.visible_line_text(2), Some("two".into()));
        assert_eq!(buffer.visible_line_text(3), Some("three".into()));
    }

    #[test]
    fn redo_restores_org_ranges_through_all_reinserted_lines() {
        let text = "head\n[[a][one]]\n[[b][two]]\n[[c][three]]\ntail\n";
        let mut buffer = org_buffer("");
        buffer.begin_undo_group();
        buffer.insert_str(text);
        buffer.finish_undo_group(false);
        buffer.undo().unwrap();
        buffer.redo().unwrap();
        assert_eq!(buffer.contents(), text);
        assert_eq!(buffer.visible_line_text(1), Some("one".into()));
        assert_eq!(buffer.visible_line_text(2), Some("two".into()));
        assert_eq!(buffer.visible_line_text(3), Some("three".into()));
    }

    #[test]
    fn undo_and_redo_adjust_markers_like_ordinary_insertions() {
        let mut buffer = Buffer::new();
        buffer.insert_str("abcdef");
        let marker = buffer.create_marker(5);
        buffer.begin_undo_group();
        buffer.delete_range(0, 2).unwrap();
        buffer.finish_undo_group(false);
        assert_eq!(buffer.marker_position(marker), Some(3));
        buffer.undo().unwrap();
        assert_eq!(buffer.marker_position(marker), Some(5));
        buffer.redo().unwrap();
        assert_eq!(buffer.marker_position(marker), Some(3));
    }

    #[test]
    fn removed_marker_slots_are_reused() {
        let mut buffer = Buffer::new();
        for _ in 0..1_000 {
            let marker = buffer.create_marker(0);
            buffer.remove_marker(marker);
        }
        assert_eq!(buffer.live_marker_count(), 0);
        assert_eq!(buffer.markers.len(), 1);
    }
}
