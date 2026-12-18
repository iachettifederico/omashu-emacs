//! Git-backed project discovery and file enumeration for `project-find-file`.

use std::{path::{Path, PathBuf}, process::{Command, Stdio}, sync::atomic::{AtomicUsize, Ordering}, thread, time::Duration};

static CONSULT_FILE_ENUMERATIONS: AtomicUsize = AtomicUsize::new(0);

/// Reset the consult-find enumeration counter used by integration regressions.
#[doc(hidden)]
pub fn reset_consult_file_enumeration_count() { CONSULT_FILE_ENUMERATIONS.store(0, Ordering::Relaxed); }

/// Number of times this process has enumerated a consult-find project.
#[doc(hidden)]
pub fn consult_file_enumeration_count() -> usize { CONSULT_FILE_ENUMERATIONS.load(Ordering::Relaxed) }

/// Generous: big repositories list thousands of files; this only guards against a hung git.
const GIT_TIMEOUT: Duration = Duration::from_secs(5);

/// Returns the nearest ancestor of `directory` containing a Git administrative
/// entry.  A `.git` directory and a worktree's `.git` file both identify a root.
pub fn root_from_directory(directory: &Path) -> Option<PathBuf> {
    directory.ancestors().find(|candidate| candidate.join(".git").is_dir() || candidate.join(".git").is_file()).map(Path::to_path_buf)
}

/// Lists tracked plus untracked, non-ignored paths in Git's recorded order.
/// The process is started only by an explicit project command and is killed
/// after a bounded wait, so constructing an editor never starts a process.
/// Lists files for `consult-find`: fd is Consult's fast recursive source, while
/// a portable `find` fallback keeps the command usable on systems without fd.
/// Both commands return project-root-relative paths and omit Git metadata.
pub fn consult_files(root: &Path) -> Result<Vec<String>, String> {
    CONSULT_FILE_ENUMERATIONS.fetch_add(1, Ordering::Relaxed);
    let fd = Command::new("fd").args(["--type", "f", "--strip-cwd-prefix"])
        .current_dir(root).stdout(Stdio::piped()).stderr(Stdio::null()).output();
    let output = match fd {
        Ok(output) if output.status.success() => output,
        Ok(_) | Err(_) => Command::new("find").args([".", "-type", "f", "-not", "-path", "./.git/*"])
            .current_dir(root).stdout(Stdio::piped()).stderr(Stdio::null()).output()
            .map_err(|error| format!("could not list project files: {error}"))?,
    };
    if !output.status.success() { return Err("could not list project files".into()); }
    let mut files: Vec<String> = String::from_utf8_lossy(&output.stdout).lines()
        .map(|path| path.strip_prefix("./").unwrap_or(path).to_owned()).collect();
    files.sort();
    Ok(files)
}

pub fn files(root: &Path) -> Result<Vec<String>, String> {
    let mut child = Command::new("git").args(["ls-files", "-co", "--exclude-standard"])
        .current_dir(root).stdout(Stdio::piped()).stderr(Stdio::null())
        .spawn().map_err(|error| format!("could not list project files: {error}"))?;
    // Read stdout on its own thread while waiting: git blocks once the pipe buffer
    // (~64 KB) is full, so waiting for exit before reading deadlocks on big projects.
    let mut stdout = child.stdout.take().expect("stdout is piped");
    let (sender, receiver) = std::sync::mpsc::channel();
    thread::spawn(move || {
        let mut bytes = Vec::new();
        let result = std::io::Read::read_to_end(&mut stdout, &mut bytes).map(|_| bytes);
        let _ = sender.send(result);
    });
    match receiver.recv_timeout(GIT_TIMEOUT) {
        Ok(Ok(bytes)) => {
            let status = child.wait().map_err(|error| format!("could not list project files: {error}"))?;
            if !status.success() { return Err("could not list project files".into()); }
            Ok(String::from_utf8_lossy(&bytes).lines().map(str::to_owned).collect())
        }
        Ok(Err(error)) => {
            let _ = child.kill();
            let _ = child.wait();
            Err(format!("could not read project files: {error}"))
        }
        Err(_) => {
            let _ = child.kill();
            let _ = child.wait();
            Err("project file listing timed out".into())
        }
    }
}
