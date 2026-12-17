use std::{env, fs, path::PathBuf, process::ExitCode, sync::Arc};

use my_emacs::{buffer::Buffer, editor::Editor, render::run_window_with_server, server::Server};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("my-emacs: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let (path, init, test_socket) = parse_args(env::args().skip(1))?;
    let mut editor = open_startup_editor(&path)?;
    // The editor's own data (backups, files-buffers-m12 L2) lives in ~/.my-emacs.
    if let Some(directory) = my_emacs::backup::default_data_directory() { editor.set_data_directory(directory); }
    match init {
        Some(path) => editor.load_init(path),
        None => {
            if let Some(path) = Editor::default_init_path() {
                editor.load_default_init(path);
            }
        }
    }
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned());
    // Library editors and tests never create runtime sockets; only the application owns one.
    let server = match &test_socket {
        Some(path) => Server::start_test_at(path, Arc::new(|| {}))?,
        None => Server::start_default(Arc::new(|| {}))?,
    };
    let pid_file = test_socket.as_ref().map(|_| server.socket_path().parent().expect("socket always has parent").join("my-emacs.pid"));
    if let Some(pid_file) = &pid_file { fs::write(pid_file, std::process::id().to_string()).map_err(|error| format!("could not write test server PID: {error}"))?; }
    let result = run_window_with_server(editor, format!("my-emacs — {file_name}"), Some(server));
    if let Some(pid_file) = pid_file { let _ = fs::remove_file(pid_file); }
    result
}

/// Opens startup files through `Editor::find_file`, matching interactive find-file's
/// parent-directory creation behavior.
fn open_startup_editor(path: &std::path::Path) -> Result<Editor, String> {
    // Start from the real Ruby scratch buffer, then visit the requested path.  Starting
    // with `Buffer::new()` makes that empty caller-owned `*scratch*` survive after the
    // file is selected, instead of the standard welcome-buffer created by BufferList.
    let mut editor = Editor::with_system_clipboard(Buffer::scratch())?;
    // A directory argument opens dired, like `emacs <directory>` (dired-m7 L8).
    if path.is_dir() { editor.dired(path); } else { editor.find_file(path).map_err(|error| format!("could not open {}: {error}", path.display()))?; }
    Ok(editor)
}

fn parse_args(args: impl Iterator<Item = String>) -> Result<(PathBuf, Option<PathBuf>, Option<PathBuf>), String> {
    let mut path = None;
    let mut init = None;
    let mut test_socket = None;
    let mut args = args.peekable();
    while let Some(argument) = args.next() {
        if argument == "--init" {
            let value = args.next().ok_or_else(|| "--init requires a path\nusage: my-emacs [--init <path>] [--test-server <socket-path>] <file>".to_owned())?;
            if init.replace(PathBuf::from(value)).is_some() {
                return Err("--init may only be given once\nusage: my-emacs [--init <path>] [--test-server <socket-path>] <file>".to_owned());
            }
        } else if argument == "--test-server" {
            let value = args.next().ok_or_else(|| "--test-server requires a socket path\nusage: my-emacs [--init <path>] [--test-server <socket-path>] <file>".to_owned())?;
            if test_socket.replace(PathBuf::from(value)).is_some() {
                return Err("--test-server may only be given once\nusage: my-emacs [--init <path>] [--test-server <socket-path>] <file>".to_owned());
            }
        } else if argument.starts_with('-') {
            return Err(format!("unknown option: {argument}\nusage: my-emacs [--init <path>] [--test-server <socket-path>] <file>"));
        } else if path.replace(PathBuf::from(argument)).is_some() {
            return Err("expected exactly one file path\nusage: my-emacs [--init <path>] <file>".to_owned());
        }
    }
    path.map(|path| (path, init, test_socket)).ok_or_else(|| "missing file path\nusage: my-emacs [--init <path>] [--test-server <socket-path>] <file>".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_file_creates_missing_parent_directories() {
        let temp = tempfile::tempdir().unwrap(); let file = temp.path().join("a/b/new.rb");
        let editor = open_startup_editor(&file).unwrap();
        assert_eq!(editor.buffer().file_path(), Some(file.as_path()));
        assert!(file.parent().unwrap().is_dir());
    }
}
