//! Persistent file positions for M12 S6 (`save-place-mode`).
//!
//! The `places` file is UTF-8 text.  Legacy file entries are
//! `CHAR_OFFSET<TAB>PATH`; Dired entries are `dired-filename<TAB>DIRECTORY<TAB>FILE`.
//! Offsets are zero-based Rope character offsets.  Malformed lines are ignored so a
//! damaged file cannot prevent opening or closing an editor.

use std::{fs::{self, OpenOptions}, io::{Read, Write}, path::{Path, PathBuf}, sync::atomic::{AtomicUsize, Ordering}};
use serde::{Deserialize, Serialize};

/// Emacs's default `save-place-limit`.
pub const LIMIT: usize = 400;
/// A corrupt places file must not consume unbounded memory at startup.
const MAX_FILE_BYTES: u64 = 1024 * 1024;
static TEMPFILE_COUNTER: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    File { path: PathBuf, position: usize },
    Dired { directory: PathBuf, filename: PathBuf },
}

pub fn load(file: &Path) -> Vec<Place> {
    let Ok(metadata) = fs::metadata(file) else { return Vec::new(); };
    if metadata.len() > MAX_FILE_BYTES { return Vec::new(); }
    let Ok(input) = fs::File::open(file) else { return Vec::new(); };
    let mut contents = String::new();
    if input.take(MAX_FILE_BYTES + 1).read_to_string(&mut contents).is_err() || contents.len() as u64 > MAX_FILE_BYTES { return Vec::new(); }
    let mut entries = Vec::new();
    for line in contents.lines() {
        let entry = decode(line);
        let Some(entry) = entry else { continue; };
        if entries.iter().any(|existing| same_place(existing, &entry)) { continue; }
        entries.push(entry);
        if entries.len() == LIMIT { break; }
    }
    entries
}

pub fn restore(entries: &[Place], path: &Path, size: usize) -> Option<usize> {
    let path = absolute(path)?;
    entries.iter().find_map(|entry| match entry { Place::File { path: stored, position } if stored == &path => Some((*position).min(size)), _ => None })
}

pub fn restore_dired(entries: &[Place], directory: &Path) -> Option<PathBuf> {
    let directory = absolute(directory)?;
    entries.iter().find_map(|entry| match entry { Place::Dired { directory: stored, filename } if stored == &directory => Some(filename.clone()), _ => None })
}

pub fn record(entries: &mut Vec<Place>, path: &Path, point: usize) {
    let Some(path) = absolute(path) else { return; };
    // Emacs does not retain its one-based point-min (1), and removes an older place.
    entries.retain(|entry| !matches!(entry, Place::File { path: stored, .. } if stored == &path));
    if point == 0 { return; }
    entries.insert(0, Place::File { path, position: point });
    entries.truncate(LIMIT);
}

/// Records Dired's selected filename rather than its materialized buffer offset.
pub fn record_dired(entries: &mut Vec<Place>, directory: &Path, filename: Option<PathBuf>) {
    let Some(directory) = absolute(directory) else { return; };
    entries.retain(|entry| !matches!(entry, Place::Dired { directory: stored, .. } if stored == &directory));
    if let Some(filename) = filename { entries.insert(0, Place::Dired { directory, filename }); }
    entries.truncate(LIMIT);
}

/// Drops unreadable local file places as `save-place-forget-unreadable-files` does, then atomically writes them.
pub fn write(file: &Path, entries: &mut Vec<Place>) {
    entries.retain(|entry| !matches!(entry, Place::File { path, .. } if !path.is_file()));
    let Some(directory) = file.parent() else { return; };
    if fs::create_dir_all(directory).is_err() { return; }
    let temporary = directory.join(format!(".omashu-emacs-places-{}-{}.tmp", std::process::id(), TEMPFILE_COUNTER.fetch_add(1, Ordering::Relaxed)));
    let Ok(mut output) = OpenOptions::new().write(true).create_new(true).open(&temporary) else { return; };
    let result = (|| -> std::io::Result<()> {
        for entry in entries.iter() { writeln!(output, "{}", encode(entry)?)?; }
        output.sync_all()?;
        fs::rename(&temporary, file)?;
        fs::File::open(directory)?.sync_all()
    })();
    if result.is_err() { let _ = fs::remove_file(temporary); }
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
enum EscapedPlace {
    File { path: PathBuf, position: usize },
    Dired { directory: PathBuf, filename: PathBuf },
}

fn decode(line: &str) -> Option<Place> {
    if line.starts_with('{') {
        return match serde_json::from_str(line).ok()? {
            EscapedPlace::File { path, position } if !path.as_os_str().is_empty() => Some(Place::File { path, position }),
            EscapedPlace::Dired { directory, filename } if !directory.as_os_str().is_empty() && !filename.as_os_str().is_empty() => Some(Place::Dired { directory, filename }),
            _ => None,
        };
    }
    let fields = line.split('\t').collect::<Vec<_>>();
    match fields.as_slice() {
        ["dired-filename", directory, filename] if !directory.is_empty() && !filename.is_empty() => Some(Place::Dired { directory: PathBuf::from(directory), filename: PathBuf::from(filename) }),
        [position, path] if !path.is_empty() => position.parse::<usize>().ok().map(|position| Place::File { path: PathBuf::from(path), position }),
        _ => None,
    }
}

fn encode(entry: &Place) -> Result<String, serde_json::Error> {
    let escaped = match entry {
        Place::File { path, position } => EscapedPlace::File { path: path.clone(), position: *position },
        Place::Dired { directory, filename } => EscapedPlace::Dired { directory: directory.clone(), filename: filename.clone() },
    };
    let has_separator = match entry {
        Place::File { path, .. } => path.to_string_lossy().contains(['\t', '\n', '\r']),
        Place::Dired { directory, filename } => directory.to_string_lossy().contains(['\t', '\n', '\r']) || filename.to_string_lossy().contains(['\t', '\n', '\r']),
    };
    if has_separator { return serde_json::to_string(&escaped); }
    Ok(match entry {
        Place::File { path, position } => format!("{position}\t{}", path.display()),
        Place::Dired { directory, filename } => format!("dired-filename\t{}\t{}", directory.display(), filename.display()),
    })
}

fn same_place(left: &Place, right: &Place) -> bool {
    match (left, right) {
        (Place::File { path: left, .. }, Place::File { path: right, .. }) => left == right,
        (Place::Dired { directory: left, .. }, Place::Dired { directory: right, .. }) => left == right,
        _ => false,
    }
}

fn absolute(path: &Path) -> Option<PathBuf> {
    if path.is_absolute() { Some(path.to_path_buf()) } else { std::env::current_dir().ok().map(|directory| directory.join(path)) }
}
