//! Persistent recent files for Consult buffer sources.
//!
//! The `recentf` file is JSON so paths containing line separators retain their
//! identity.  It is only written when the embedding application opted into a
//! data directory.

use std::{fs::{self, OpenOptions}, io::Write, path::{Path, PathBuf}, sync::atomic::{AtomicUsize, Ordering}};

const LIMIT: usize = 400;
static TEMPFILE_COUNTER: AtomicUsize = AtomicUsize::new(0);

pub fn load(file: &Path) -> Vec<PathBuf> {
    let Ok(contents) = fs::read_to_string(file) else { return Vec::new(); };
    serde_json::from_str::<Vec<PathBuf>>(&contents).unwrap_or_default().into_iter().filter(|path| !path.as_os_str().is_empty()).take(LIMIT).collect()
}

pub fn record(entries: &mut Vec<PathBuf>, path: &Path) {
    let path = absolute(path);
    entries.retain(|entry| entry != &path);
    entries.insert(0, path);
    entries.truncate(LIMIT);
}

pub fn write(file: &Path, entries: &[PathBuf]) {
    let Some(directory) = file.parent() else { return; };
    if fs::create_dir_all(directory).is_err() { return; }
    let temporary = directory.join(format!(".omashu-emacs-recentf-{}-{}.tmp", std::process::id(), TEMPFILE_COUNTER.fetch_add(1, Ordering::Relaxed)));
    let Ok(mut output) = OpenOptions::new().write(true).create_new(true).open(&temporary) else { return; };
    let result = (|| -> std::io::Result<()> {
        output.write_all(serde_json::to_string(entries).expect("paths serialize").as_bytes())?;
        output.write_all(b"\n")?;
        output.sync_all()?;
        fs::rename(&temporary, file)?;
        fs::File::open(directory)?.sync_all()
    })();
    if result.is_err() { let _ = fs::remove_file(temporary); }
}

fn absolute(path: &Path) -> PathBuf {
    if path.is_absolute() { path.to_path_buf() } else { std::env::current_dir().map(|directory| directory.join(path)).unwrap_or_else(|_| path.to_path_buf()) }
}
