//! Dired directory-listing support (milestone 7, T3).

use std::{
    io::Read,
    path::PathBuf,
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant, SystemTime},
};

use crate::buffer::Buffer;

/// A listing entry retained separately from its rendered line for later Dired commands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub target: Option<String>,
    /// Dired's mark column: space, `*`, `D`, or `C`.
    pub mark: char,
    icon: crate::icons::DiredIcon,
    line: String,
}

/// File classification retained from GNU ls for display-only Dired decoration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind { Directory, Regular, Symlink, Executable }

/// Character-cell ranges of Dired's materialized detail columns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DetailColumns {
    pub permissions: std::ops::Range<usize>,
    pub size: std::ops::Range<usize>,
    pub date: std::ops::Range<usize>,
    pub name: std::ops::Range<usize>,
}

/// Read-only rendering information for one visible Dired entry line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineDecoration {
    pub kind: EntryKind,
    /// Icon kind computed during the listing read, never during rendering.
    pub icon: crate::icons::DiredIcon,
    pub mark: char,
    pub mode: String,
    pub details: Option<DetailColumns>,
    /// Filename range in the materialized line, including its two mark columns.
    pub name: std::ops::Range<usize>,
}

/// diredfl face ranges for a line decoration.  These ranges decorate only drawing;
/// no face or icon is inserted into the Dired buffer.
pub fn face_ranges(decoration: &LineDecoration) -> Vec<(std::ops::Range<usize>, &'static str)> {
    let mut ranges = Vec::new();
    match decoration.mark {
        '*' | 'C' => ranges.push((0..1, "diredfl-flag-mark")),
        'D' => ranges.push((0..1, "diredfl-deletion")),
        _ => {}
    }
    let name_face = match decoration.kind {
        EntryKind::Directory => "diredfl-dir-name",
        EntryKind::Symlink => "diredfl-symlink",
        EntryKind::Regular | EntryKind::Executable => "diredfl-file-name",
    };
    ranges.push((decoration.name.clone(), name_face));
    if let Some(details) = &decoration.details {
        for (column, permission) in decoration.mode.chars().enumerate() {
            let face = match permission {
                'r' => "diredfl-read-priv", 'w' => "diredfl-write-priv",
                'x' | 's' | 'S' => "diredfl-exec-priv", _ => "diredfl-no-priv",
            };
            ranges.push((details.permissions.start + column..details.permissions.start + column + 1, face));
        }
        ranges.push((details.size.clone(), "diredfl-number"));
        ranges.push((details.date.clone(), "diredfl-date-time"));
    }
    ranges
}

/// The state and two display forms of a Dired directory buffer.
#[derive(Clone, Debug)]
pub struct Listing {
    pub directory: PathBuf,
    pub entries: Vec<Entry>,
    omit: bool,
    narrow_filter: Option<String>,
    details_shown: bool,
    directory_mtime: Option<SystemTime>,
    last_auto_revert_check: Instant,
    /// Available bytes from Emacs-equivalent `df -Pk`, sampled once per read.
    free_space: Option<u64>,
}

const LS_TIMEOUT: Duration = Duration::from_secs(5);

/// Runs the user's Dired `ls` command and retains each parsed entry.
///
/// Stdout is drained concurrently with the child: waiting before reading can deadlock when a
/// large directory fills the pipe. The timeout covers output completion and always reaps a child
/// that is killed for exceeding it.
pub fn read_directory(directory: PathBuf, omit: bool) -> Result<Listing, String> {
    let mut child = Command::new("ls")
        .args(["-aBhl", "--group-directories-first", "--"])
        .arg(&directory)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("could not list {}: {error}", directory.display()))?;
    let mut stdout = child.stdout.take().expect("stdout is piped");
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut bytes = Vec::new();
        let result = stdout.read_to_end(&mut bytes).map(|_| bytes);
        let _ = sender.send(result);
    });
    let bytes = match receiver.recv_timeout(LS_TIMEOUT) {
        Ok(Ok(bytes)) => bytes,
        Ok(Err(error)) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("could not read directory listing: {error}"));
        }
        Err(mpsc::RecvTimeoutError::Timeout) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err("directory listing timed out".into());
        }
        Err(error) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("directory listing worker failed: {error}"));
        }
    };
    let status = child.wait().map_err(|error| format!("could not wait for directory listing: {error}"))?;
    if !status.success() { return Err(format!("could not list {}", directory.display())); }
    let entries = String::from_utf8_lossy(&bytes).lines().filter_map(parse_listing_line).map(|mut entry| {
        let path = directory.join(&entry.name);
        // `ls` quoting makes its rendered target unsuitable as a parser boundary.  We only
        // need target presence for the materialized arrow, so obtain it from the filesystem.
        if entry.target.is_some() { entry.target = std::fs::read_link(&path).ok().map(|target| target.display().to_string()); }
        let mode = entry.line.chars().next();
        entry.icon = if mode == Some('d') || (mode == Some('l') && path.is_dir()) {
            crate::icons::icon_for_directory(&path)
        } else if mode == Some('l') { crate::icons::DiredIcon::Symlink }
        else if mode == Some('-') && entry.line.chars().skip(1).any(|permission| matches!(permission, 'x' | 's' | 'S')) { crate::icons::DiredIcon::Executable }
        else { crate::icons::DiredIcon::Regular };
        entry
    }).collect();
    let directory_mtime = directory_metadata_mtime(&directory);
    let free_space = free_disk_space(&directory);
    Ok(Listing { directory, entries, omit, narrow_filter: None, details_shown: false, directory_mtime, last_auto_revert_check: Instant::now(), free_space })
}

/// Runs `df` in a worker and waits only briefly, matching Emacs's external
/// free-space probe without making a frame render or an unavailable mount hang.
fn free_disk_space(directory: &std::path::Path) -> Option<u64> {
    let directory = directory.to_path_buf();
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let result = Command::new("df").args(["-Pk", "--"]).arg(directory).output().ok()
            .and_then(|output| output.status.success().then_some(output.stdout))
            .and_then(|output| String::from_utf8(output).ok())
            .and_then(|output| output.lines().last().and_then(|line| line.split_whitespace().nth(3))?.parse::<u64>().ok())
            .and_then(|kilobytes| kilobytes.checked_mul(1024));
        let _ = sender.send(result);
    });
    receiver.recv_timeout(Duration::from_millis(250)).ok().flatten()
}

/// Emacs 31.1 `(file-size-human-readable BYTES 'iec " " "B")`.
pub fn format_free_space(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() { value /= 1024.0; unit += 1; }
    if unit == 0 { return format!("{bytes} B"); }
    let value = (value * 10.0).round() / 10.0;
    let number = if value.fract() == 0.0 { format!("{value:.0}") } else { format!("{value:.1}") };
    format!("{number} {}", UNITS[unit])
}


/// Parses one GNU `ls -l` record. The first mode character, rather than a filename
/// substring, decides whether the rendered ` -> target` suffix is meaningful.
pub fn parse_listing_line(line: &str) -> Option<Entry> {
    if line.starts_with("total ") { return None; }
    let mode = line.split_whitespace().next()?;
    let mut remainder = line;
    for _ in 0..8 {
        let end = remainder.find(char::is_whitespace)?;
        remainder = remainder[end..].trim_start_matches(char::is_whitespace);
    }
    (!remainder.is_empty()).then(|| {
        let (name, target) = if mode.starts_with('l') {
            remainder.split_once(" -> ").map_or((remainder, None), |(name, target)| (name, Some(target.to_owned())))
        } else { (remainder, None) };
        Entry { name: name.to_owned(), target, mark: ' ', icon: crate::icons::DiredIcon::Regular, line: line.to_owned() }
    })
}

impl Listing {
    pub fn toggle_details(&mut self) { self.details_shown = !self.details_shown; }

    pub fn details_shown(&self) -> bool { self.details_shown }

    pub fn set_details_shown(&mut self, shown: bool) { self.details_shown = shown; }

    pub fn omit_enabled(&self) -> bool { self.omit }

    pub fn toggle_omit(&mut self) { self.omit = !self.omit; }

    /// The entries hidden by the omit pattern, excluding Dired's structural `.` row.
    pub fn hidden_count(&self) -> usize {
        if self.omit { self.entries.iter().filter(|entry| entry.name != "." && omitted(&entry.name)).count() } else { 0 }
    }

    /// Applies Dired Narrow's default, literal substring filter to visible entries.
    pub fn set_narrow_filter(&mut self, filter: Option<String>) { self.narrow_filter = filter.filter(|filter| !filter.is_empty()); }

    fn is_visible(&self, entry: &Entry) -> bool {
        (!self.omit || !omitted(&entry.name))
            && self.narrow_filter.as_ref().is_none_or(|filter| entry.name.contains(filter))
    }

    /// Returns the final visible entry, useful when Dired Narrow narrows point with its listing.
    pub fn last_visible_entry_name(&self) -> Option<String> {
        self.entries.iter().rfind(|entry| self.is_visible(entry)).map(|entry| entry.name.clone())
    }

    pub fn entry_on_line_mut(&mut self, line: usize) -> Option<&mut Entry> {
        let index = line.checked_sub(1)?;
        let omit = self.omit;
        let filter = self.narrow_filter.clone();
        self.entries.iter_mut().filter(|entry| (!omit || !omitted(&entry.name)) && filter.as_ref().is_none_or(|filter| entry.name.contains(filter))).nth(index)
    }

    pub fn marked_entries(&self, mark: char) -> Vec<Entry> {
        self.entries.iter().filter(|entry| entry.mark == mark).cloned().collect()
    }

    /// Marks on omitted or narrowed rows are retained, but operations see only rows Dired shows.
    pub fn visible_marked_entries(&self, mark: char) -> Vec<Entry> {
        self.entries.iter().filter(|entry| entry.mark == mark && self.is_visible(entry)).cloned().collect()
    }

    pub fn clear_marks(&mut self) -> usize {
        let count = self.entries.iter().filter(|entry| entry.mark != ' ').count();
        for entry in &mut self.entries { entry.mark = ' '; }
        count
    }

    /// Returns the entry rendered on `line`, where line zero is the Dired header.
    pub fn entry_on_line(&self, line: usize) -> Option<&Entry> {
        line.checked_sub(1).and_then(|index| self.entries.iter().filter(|entry| self.is_visible(entry)).nth(index))
    }

    /// Returns the next time this listing needs its bounded auto-revert metadata probe.
    pub fn next_auto_revert_deadline(&self) -> Instant { self.last_auto_revert_check + Duration::from_secs(1) }

    /// Display-only free-space suffix recorded when this listing was read.
    pub fn free_space_hint(&self) -> Option<String> { self.free_space.map(|bytes| format!(" ({} available)", format_free_space(bytes))) }

    /// Returns the displayed filename column for a Dired entry line.
    pub fn filename_column(&self, line: usize) -> Option<usize> {
        let entry = self.entry_on_line(line)?;
        Some(2 + if self.details_shown { entry.line.find(&entry.name)? } else { 0 })
    }

    /// Decoration data for visible buffer lines, including the header's `None` entry.
    /// This is derived from the Listing only; it never changes buffer text or point.
    pub fn visible_line_decorations(&self) -> Vec<Option<LineDecoration>> {
        std::iter::once(None).chain(self.entries.iter().filter(|entry| self.is_visible(entry)).map(|entry| {
            let mode = entry.line.split_whitespace().next().unwrap_or_default().to_owned();
            let kind = if entry.target.is_some() || mode.starts_with('l') { EntryKind::Symlink }
                else if mode.starts_with('d') { EntryKind::Directory }
                else if mode.chars().skip(1).any(|permission| matches!(permission, 'x' | 's' | 'S')) { EntryKind::Executable }
                else { EntryKind::Regular };
            // Decorations use the materialized buffer row, not ls's permanent detail
            // coordinates: hidden details render `  name`, while shown details retain ls.
            let name_start = 2 + if self.details_shown { entry.line[..entry.line.find(&entry.name).unwrap_or(0)].chars().count() } else { 0 };
            let details = self.details_shown.then(|| {
                let fields = entry.line.split_whitespace().collect::<Vec<_>>();
                let offset = |field: &str| 2 + entry.line[..entry.line.find(field).unwrap_or(0)].chars().count();
                let permissions = 2..2 + mode.chars().count();
                let size_start = offset(fields.get(4).copied().unwrap_or_default());
                let date_start = offset(fields.get(5).copied().unwrap_or_default());
                let date_end = offset(fields.get(7).copied().unwrap_or_default()) + fields.get(7).copied().unwrap_or_default().chars().count();
                DetailColumns { permissions, size: size_start..size_start + fields.get(4).copied().unwrap_or_default().chars().count(), date: date_start..date_end, name: name_start..name_start + entry.name.chars().count() }
            });
            Some(LineDecoration { kind, icon: entry.icon, mark: entry.mark, mode, details, name: name_start..name_start + entry.name.chars().count() })
        })).collect()
    }

    /// Marks this listing checked and reports whether its directory mtime changed.
    /// The metadata probe is constant work; directory entries are only re-read on a change.
    pub fn auto_revert_due(&mut self, now: Instant) -> bool {
        if now.duration_since(self.last_auto_revert_check) < Duration::from_secs(1) { return false; }
        self.last_auto_revert_check = now;
        directory_metadata_mtime(&self.directory) != self.directory_mtime
    }

    pub fn buffer_name(&self) -> String {
        self.directory.file_name().filter(|name| !name.is_empty()).map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.directory.display().to_string())
    }

    /// Materializes the currently visible form. Hidden details are not buffer text, so rendering,
    /// point offsets, and columns all share the same character coordinates.
    pub fn to_buffer(&self) -> Result<Buffer, String> {
        let mut text = format!("  {}:\n", self.directory.display());
        let mut point = None;
        for entry in self.entries.iter().filter(|entry| self.is_visible(entry)) {
            let start = text.chars().count();
            if self.details_shown {
                text.push(entry.mark);
                text.push(' ');
                text.push_str(&entry.line);
            } else {
                text.push(entry.mark);
                text.push(' ');
                text.push_str(&entry.name);
                if entry.target.is_some() { text.push_str(" -> "); }
            }
            text.push('\n');
            if point.is_none() && entry.name != "." && entry.name != ".." {
                point = Some(start + 2 + if self.details_shown { entry.line.find(&entry.name).unwrap_or(0) } else { 0 });
            }
        }
        let mut buffer = Buffer::new();
        buffer.insert_str(&text);
        buffer.set_point(point.unwrap_or(0))?;
        buffer.set_mode_name("dired-mode");
        buffer.set_read_only(true);
        // A dired buffer's default-directory is the directory it shows.
        buffer.set_default_directory(Some(self.directory.clone()));
        Ok(buffer)
    }
}

fn directory_metadata_mtime(directory: &std::path::Path) -> Option<SystemTime> {
    std::fs::metadata(directory).ok().and_then(|metadata| metadata.modified().ok())
}

fn omitted(name: &str) -> bool {
    name == "." || name.starts_with('#') || name.starts_with(".#") || (name.starts_with('.') && name != "..")
}
