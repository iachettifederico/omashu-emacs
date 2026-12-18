//! Emacs-compatible numbered file backups (M12 S4).

use std::{fs, io, path::{Path, PathBuf}, sync::atomic::{AtomicUsize, Ordering}};

const KEPT_OLDEST: usize = 2;
const KEPT_NEWEST: usize = 6;
static TEMPFILE_COUNTER: AtomicUsize = AtomicUsize::new(0);

/// The default data directory specified for this editor.
pub fn default_data_directory() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".omashu-emacs"))
}

/// Copies `source` into the next numbered backup, retaining two oldest and six newest versions.
pub fn create(source: &Path, directory: &Path) -> io::Result<()> {
    let source = fs::canonicalize(source)?;
    fs::create_dir_all(directory)?;
    let stem = backup_stem(&source);
    let versions = versions(directory, &stem)?;
    let version = versions.last().map_or(1, |(version, _)| version + 1);
    copy_atomically(&source, &directory.join(format!("{stem}.~{version}~")))?;
    prune(directory, &stem, &versions)?;
    Ok(())
}

/// Emacs falls back to this flat backup name when its configured directory is unwritable.
pub fn fallback_path(directory: &Path) -> PathBuf { directory.parent().unwrap_or(directory).join("%backup%~") }

/// Makes the numbered backup, falling back to the data directory without blocking a save.
/// Returns whether the primary numbered backup succeeded.
pub fn create_or_fallback(source: &Path, directory: &Path) -> Result<bool, io::Error> {
    match create(source, directory) {
        Ok(()) => Ok(true),
        Err(_) => copy_atomically(source, &fallback_path(directory)).map(|_| false),
    }
}

/// Mirrors Emacs 31: double literal `!` before replacing separators with `!`.
/// This encoding itself maps `/x/!y` and `/x!/y` to the same name; as Emacs
/// does, those paths share their backup history rather than trying to decode it.
fn backup_stem(path: &Path) -> String { path.display().to_string().replace('!', "!!").replace('/', "!") }

fn versions(directory: &Path, stem: &str) -> io::Result<Vec<(usize, PathBuf)>> {
    let prefix = format!("{stem}.~");
    let mut result = Vec::new();
    for entry in fs::read_dir(directory)? {
        let entry = entry?; let name = entry.file_name(); let name = name.to_string_lossy();
        // Emacs identifies this file's backups from its encoded name, never by
        // decoding an ambiguous `!` sequence back into a source path.
        let Some(number) = name.strip_prefix(&prefix).and_then(|rest| rest.strip_suffix('~')).and_then(|number| number.parse().ok()) else { continue; };
        result.push((number, entry.path()));
    }
    result.sort_by_key(|(number, _)| *number);
    Ok(result)
}

/// Write beside `destination` and rename over it, so an existing symlink is
/// replaced rather than opened and followed.
fn copy_atomically(source: &Path, destination: &Path) -> io::Result<()> {
    let directory = destination.parent().unwrap_or_else(|| Path::new("."));
    let temporary = directory.join(format!(".omashu-emacs-backup-{}-{}.tmp", std::process::id(), TEMPFILE_COUNTER.fetch_add(1, Ordering::Relaxed)));
    let result = (|| -> io::Result<()> {
        let mut input = fs::File::open(source)?;
        let permissions = input.metadata()?.permissions();
        let mut output = fs::OpenOptions::new().write(true).create_new(true).open(&temporary)?;
        io::copy(&mut input, &mut output)?;
        output.set_permissions(permissions)?;
        output.sync_all()?;
        fs::rename(&temporary, destination)
    })();
    if result.is_err() { let _ = fs::remove_file(&temporary); }
    result
}

fn prune(directory: &Path, stem: &str, previous: &[(usize, PathBuf)]) -> io::Result<()> {
    let mut versions = previous.iter().map(|(number, path)| (*number, path.clone())).collect::<Vec<_>>();
    let next = versions.last().map_or(1, |(number, _)| number + 1);
    versions.push((next, directory.join(format!("{stem}.~{next}~"))));
    if versions.len() <= KEPT_OLDEST + KEPT_NEWEST { return Ok(()); }
    for (_, path) in versions.iter().skip(KEPT_OLDEST).take(versions.len() - KEPT_OLDEST - KEPT_NEWEST) { fs::remove_file(path)?; }
    Ok(())
}
