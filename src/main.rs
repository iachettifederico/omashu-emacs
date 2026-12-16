use std::{env, path::PathBuf, process::ExitCode, sync::Arc};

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
    let (path, init) = parse_args(env::args().skip(1))?;
    // A directory argument opens dired, like `emacs <directory>` (dired-m7 L8).
    let mut editor = if path.is_dir() {
        let mut editor = Editor::with_system_clipboard(Buffer::new())?;
        editor.dired(&path);
        editor
    } else {
        let buffer = Buffer::open(&path).map_err(|error| format!("could not open {}: {error}", path.display()))?;
        Editor::with_system_clipboard(buffer)?
    };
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
    let server = Server::start_default(Arc::new(|| {}))?;
    run_window_with_server(editor, format!("my-emacs — {file_name}"), Some(server))
}

fn parse_args(args: impl Iterator<Item = String>) -> Result<(PathBuf, Option<PathBuf>), String> {
    let mut path = None;
    let mut init = None;
    let mut args = args.peekable();
    while let Some(argument) = args.next() {
        if argument == "--init" {
            let value = args.next().ok_or_else(|| "--init requires a path\nusage: my-emacs [--init <path>] <file>".to_owned())?;
            if init.replace(PathBuf::from(value)).is_some() {
                return Err("--init may only be given once\nusage: my-emacs [--init <path>] <file>".to_owned());
            }
        } else if argument.starts_with('-') {
            return Err(format!("unknown option: {argument}\nusage: my-emacs [--init <path>] <file>"));
        } else if path.replace(PathBuf::from(argument)).is_some() {
            return Err("expected exactly one file path\nusage: my-emacs [--init <path>] <file>".to_owned());
        }
    }
    path.map(|path| (path, init)).ok_or_else(|| "missing file path\nusage: my-emacs [--init <path>] <file>".to_owned())
}
