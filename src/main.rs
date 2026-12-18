use std::{env, fs, path::PathBuf, process::ExitCode, sync::Arc};

use omashu_emacs::{buffer::Buffer, editor::Editor, render::run_window_with_server_size, server::Server};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("omashu-emacs: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let (path, init, test_socket, test_window_size) = parse_args(env::args().skip(1))?;
    // Init (and its after-init hook) runs before an initial file is visited, as in Emacs.
    let mut editor = open_startup_editor(None)?;
    // The editor's own data (backups, files-buffers-m12 L2) lives in ~/.omashu-emacs.
    if let Some(directory) = omashu_emacs::backup::default_data_directory() { editor.set_data_directory(directory); }
    match init {
        Some(path) => editor.load_init(path),
        None => {
            if let Some(path) = Editor::default_init_path() {
                editor.load_default_init(path);
            }
        }
    }
    if let Some(path) = &path {
        if path.is_dir() { editor.dired(path); }
        else { editor.find_file(path).map_err(|error| format!("could not open {}: {error}", path.display()))?; }
    }
    // Without a file (e.g. the desktop launcher) the window starts in *scratch*.
    let file_name = match &path {
        Some(path) => path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string_lossy().into_owned()),
        None => editor.buffer().name().to_owned(),
    };
    // Library editors and tests never create runtime sockets; only the application owns one.
    let server = match &test_socket {
        Some(path) => Some(Server::start_test_at(path, Arc::new(|| {}))?),
        None => start_default_server(&mut editor, || Server::start_default(Arc::new(|| {}))),
    };
    let pid_file = test_socket.as_ref().and(server.as_ref()).map(|server| server.socket_path().parent().expect("socket always has parent").join("omashu-emacs.pid"));
    if let Some(pid_file) = &pid_file { fs::write(pid_file, std::process::id().to_string()).map_err(|error| format!("could not write test server PID: {error}"))?; }
    let result = run_window_with_server_size(editor, format!("omashu-emacs — {file_name}"), server, test_window_size);
    if let Some(pid_file) = pid_file { let _ = fs::remove_file(pid_file); }
    result
}

/// Echoed when another omashu-emacs already owns the server socket.
const SERVER_ALREADY_RUNNING: &str = "Unable to start the omashu-emacs server: another omashu-emacs is already running it";

/// Like Emacs's `server-start` with a live server elsewhere, a second instance
/// still opens, without a server, and says why.  Other failures are reported too.
fn start_default_server(editor: &mut Editor, start: impl FnOnce() -> Result<Server, String>) -> Option<Server> {
    match start() {
        Ok(server) => Some(server),
        Err(error) => {
            let message = if error.contains("already running") { SERVER_ALREADY_RUNNING.to_owned() } else { format!("Unable to start the omashu-emacs server: {error}") };
            eprintln!("{message}");
            editor.eval(&format!("Editor.message({message:?})"), "<startup>");
            None
        }
    }
}

/// Opens startup files through `Editor::find_file`, matching interactive find-file's
/// parent-directory creation behavior.
fn open_startup_editor(path: Option<&std::path::Path>) -> Result<Editor, String> {
    // Start from the real Ruby scratch buffer, then visit the requested path.  Starting
    // with `Buffer::new()` makes that empty caller-owned `*scratch*` survive after the
    // file is selected, instead of the standard welcome-buffer created by BufferList.
    let mut editor = Editor::with_system_clipboard(Buffer::scratch())?;
    // No file: stay in *scratch*, like `emacs` started without arguments.
    let Some(path) = path else { return Ok(editor); };
    // A directory argument opens dired, like `emacs <directory>` (dired-m7 L8).
    if path.is_dir() { editor.dired(path); } else { editor.find_file(path).map_err(|error| format!("could not open {}: {error}", path.display()))?; }
    Ok(editor)
}

/// The optional file, `--init` path, `--test-server` socket, and test-only logical window size.
type StartupArgs = (Option<PathBuf>, Option<PathBuf>, Option<PathBuf>, Option<(u32, u32)>);

fn parse_args(args: impl Iterator<Item = String>) -> Result<StartupArgs, String> {
    let mut path = None;
    let mut init = None;
    let mut test_socket = None;
    let mut test_window_size = None;
    let mut args = args.peekable();
    while let Some(argument) = args.next() {
        if argument == "--init" {
            let value = args.next().ok_or_else(|| "--init requires a path\nusage: omashu-emacs [--init <path>] [--test-server <socket-path>] [<file>]".to_owned())?;
            if init.replace(PathBuf::from(value)).is_some() {
                return Err("--init may only be given once\nusage: omashu-emacs [--init <path>] [--test-server <socket-path>] [<file>]".to_owned());
            }
        } else if argument == "--test-server" {
            let value = args.next().ok_or_else(|| "--test-server requires a socket path\nusage: omashu-emacs [--init <path>] [--test-server <socket-path>] [--test-window-size <width>x<height>] [<file>]".to_owned())?;
            if test_socket.replace(PathBuf::from(value)).is_some() {
                return Err("--test-server may only be given once\nusage: omashu-emacs [--init <path>] [--test-server <socket-path>] [--test-window-size <width>x<height>] [<file>]".to_owned());
            }
        } else if argument == "--test-window-size" {
            let value = args.next().ok_or_else(|| "--test-window-size requires <width>x<height>\nusage: omashu-emacs [--init <path>] [--test-server <socket-path>] [--test-window-size <width>x<height>] [<file>]".to_owned())?;
            if test_window_size.replace(parse_window_size(&value)?).is_some() { return Err("--test-window-size may only be given once".to_owned()); }
        } else if argument.starts_with('-') {
            return Err(format!("unknown option: {argument}\nusage: omashu-emacs [--init <path>] [--test-server <socket-path>] [<file>]"));
        } else if path.replace(PathBuf::from(argument)).is_some() {
            return Err("expected exactly one file path\nusage: omashu-emacs [--init <path>] [<file>]".to_owned());
        }
    }
    Ok((path, init, test_socket, test_window_size))
}

fn parse_window_size(value: &str) -> Result<(u32, u32), String> {
    let (width, height) = value.split_once('x').ok_or_else(|| "--test-window-size must be <width>x<height>".to_owned())?;
    let width = width.parse().map_err(|_| "--test-window-size width must be a positive integer".to_owned())?;
    let height = height.parse().map_err(|_| "--test-window-size height must be a positive integer".to_owned())?;
    if width == 0 || height == 0 { return Err("--test-window-size dimensions must be positive".to_owned()); }
    Ok((width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_file_creates_missing_parent_directories() {
        let temp = tempfile::tempdir().unwrap(); let file = temp.path().join("a/b/new.rb");
        let editor = open_startup_editor(Some(&file)).unwrap();
        assert_eq!(editor.buffer().file_path(), Some(file.as_path()));
        assert!(file.parent().unwrap().is_dir());
    }

    #[test]
    fn no_file_argument_starts_in_the_scratch_buffer() {
        let (path, init, test_socket, test_window_size) = parse_args(std::iter::empty()).unwrap();
        assert_eq!((path, init, test_socket, test_window_size), (None, None, None, None));
        let editor = open_startup_editor(None).unwrap();
        assert_eq!(editor.buffer().name(), "*scratch*");
        assert_eq!(editor.buffer().file_path(), None);
    }

    #[test]
    fn a_second_instance_starts_without_a_server_and_says_so() {
        use std::os::unix::fs::PermissionsExt;
        let directory = tempfile::tempdir().unwrap();
        fs::set_permissions(directory.path(), fs::Permissions::from_mode(0o700)).unwrap();
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(|| {});
        let _first = Server::start_in(directory.path(), wake.clone()).unwrap();
        let mut editor = open_startup_editor(None).unwrap();
        let server = start_default_server(&mut editor, || Server::start_in(directory.path(), wake));
        assert!(server.is_none());
        assert_eq!(editor.echo_message(), SERVER_ALREADY_RUNNING);
    }

    #[test]
    fn options_without_a_file_still_parse() {
        let (path, init, _, _) = parse_args(["--init".to_owned(), "/tmp/init.rb".to_owned()].into_iter()).unwrap();
        assert_eq!((path, init), (None, Some(PathBuf::from("/tmp/init.rb"))));
    }
}
