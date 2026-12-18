//! Versioned, crash-safe undo history persistence.
//!
//! History files use JSON with `version: 1`, a stable FNV-1a hash of the saved
//! file contents, and the complete branching undo tree. Files are named like
//! undo-tree: literal `!` doubles, `/` becomes `!`, then `.` and
//! `.~undo-tree~` surround the encoded absolute path.

use std::{fs, io, path::Path, sync::atomic::{AtomicUsize, Ordering}};

use serde::{Deserialize, Serialize};

use crate::undo::UndoHistory;

const VERSION: u32 = 1;
static TEMPFILE_COUNTER: AtomicUsize = AtomicUsize::new(0);

#[derive(Deserialize, Serialize)]
struct StoredHistory {
    version: u32,
    content_hash: String,
    history: UndoHistory,
}

/// The Emacs undo-tree-compatible history file name for a visited file.
pub fn history_file_name(path: &Path) -> String {
    format!(".{}.~undo-tree~", path.display().to_string().replace('!', "!!").replace('/', "!"))
}

pub(crate) fn load(directory: Option<&Path>, path: &Path, contents: &str) -> Option<UndoHistory> {
    let directory = directory?;
    let bytes = fs::read(directory.join(history_file_name(path))).ok()?;
    let stored: StoredHistory = serde_json::from_slice(&bytes).ok()?;
    (stored.version == VERSION && stored.content_hash == content_hash(contents) && stored.history.is_valid_for_contents(contents)).then_some(stored.history)
}

pub(crate) fn save(directory: Option<&Path>, path: &Path, contents: &str, history: &UndoHistory) -> io::Result<()> {
    let Some(directory) = directory else { return Ok(()); };
    fs::create_dir_all(directory)?;
    let destination = directory.join(history_file_name(path));
    let encoded = serde_json::to_vec(&StoredHistory {
        version: VERSION,
        content_hash: content_hash(contents),
        history: history.clone(),
    }).map_err(io::Error::other)?;
    let temporary = directory.join(format!(".omashu-emacs-undo-{}-{}.tmp", std::process::id(), TEMPFILE_COUNTER.fetch_add(1, Ordering::Relaxed)));
    let result = (|| -> io::Result<()> {
        let mut file = fs::OpenOptions::new().write(true).create_new(true).open(&temporary)?;
        use std::io::Write;
        file.write_all(&encoded)?;
        file.sync_all()?;
        fs::rename(&temporary, &destination)?;
        fs::File::open(directory)?.sync_all()
    })();
    if result.is_err() { let _ = fs::remove_file(&temporary); }
    result
}

fn content_hash(contents: &str) -> String {
    let hash = contents.as_bytes().iter().fold(0xcbf29ce484222325_u64, |hash, byte| (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3));
    format!("fnv1a64:{hash:016x}")
}
