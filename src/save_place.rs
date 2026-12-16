//! Persistent file positions for M12 S6 (`save-place-mode`).
//!
//! The `places` file is UTF-8 text: one most-recent-first `CHAR_OFFSET<TAB>PATH`
//! entry per line.  Offsets are zero-based Rope character offsets.  Malformed lines
//! are ignored so a damaged file cannot prevent opening or closing an editor.

use std::{fs::{self, OpenOptions}, io::Write, path::{Path, PathBuf}, sync::atomic::{AtomicUsize, Ordering}};

/// Emacs's default `save-place-limit`.
pub const LIMIT: usize = 400;
static TEMPFILE_COUNTER: AtomicUsize = AtomicUsize::new(0);

pub fn load(file: &Path) -> Vec<(PathBuf, usize)> {
    let Ok(contents) = fs::read_to_string(file) else { return Vec::new(); };
    let mut entries = Vec::new();
    for line in contents.lines() {
        let Some((position, path)) = line.split_once('\t') else { continue; };
        let Ok(position) = position.parse::<usize>() else { continue; };
        if path.is_empty() { continue; }
        let path = PathBuf::from(path);
        if entries.iter().any(|(existing, _)| existing == &path) { continue; }
        entries.push((path, position));
        if entries.len() == LIMIT { break; }
    }
    entries
}

pub fn restore(entries: &[(PathBuf, usize)], path: &Path, size: usize) -> Option<usize> {
    let path = absolute(path)?;
    entries.iter().find(|(stored, _)| stored == &path).map(|(_, position)| (*position).min(size))
}

pub fn record(entries: &mut Vec<(PathBuf, usize)>, path: &Path, point: usize) {
    let Some(path) = absolute(path) else { return; };
    // Emacs does not retain its one-based point-min (1), and removes an older place.
    entries.retain(|(stored, _)| stored != &path);
    if point == 0 { return; }
    entries.insert(0, (path, point));
    entries.truncate(LIMIT);
}

/// Drops unreadable local paths as `save-place-forget-unreadable-files` does, then atomically writes them.
pub fn write(file: &Path, entries: &mut Vec<(PathBuf, usize)>) {
    entries.retain(|(path, _)| path.is_file());
    let Some(directory) = file.parent() else { return; };
    if fs::create_dir_all(directory).is_err() { return; }
    let temporary = directory.join(format!(".my-emacs-places-{}-{}.tmp", std::process::id(), TEMPFILE_COUNTER.fetch_add(1, Ordering::Relaxed)));
    let Ok(mut output) = OpenOptions::new().write(true).create_new(true).open(&temporary) else { return; };
    let result = (|| -> std::io::Result<()> {
        for (path, point) in entries.iter() {
            writeln!(output, "{point}\t{}", path.display())?;
        }
        output.sync_all()?;
        fs::rename(&temporary, file)?;
        fs::File::open(directory)?.sync_all()
    })();
    if result.is_err() { let _ = fs::remove_file(temporary); }
}

fn absolute(path: &Path) -> Option<PathBuf> {
    if path.is_absolute() { Some(path.to_path_buf()) } else { std::env::current_dir().ok().map(|directory| directory.join(path)) }
}
