use std::{env, path::PathBuf, process::ExitCode};

use my_emacs::{
    buffer::Buffer,
    render::{DesktopFrontend, Frontend},
};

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
    let path = parse_args(env::args().skip(1))?;
    let buffer = Buffer::open(&path).map_err(|error| format!("could not open {}: {error}", path.display()))?;
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned());
    DesktopFrontend.run(buffer, format!("my-emacs — {file_name}"))
}

fn parse_args(args: impl Iterator<Item = String>) -> Result<PathBuf, String> {
    let mut path = None;
    let mut args = args.peekable();
    while let Some(argument) = args.next() {
        if argument == "--init" {
            args.next().ok_or_else(|| "--init requires a path\nusage: my-emacs [--init <path>] <file>".to_owned())?;
        } else if argument.starts_with('-') {
            return Err(format!("unknown option: {argument}\nusage: my-emacs [--init <path>] <file>"));
        } else if path.replace(PathBuf::from(argument)).is_some() {
            return Err("expected exactly one file path\nusage: my-emacs [--init <path>] <file>".to_owned());
        }
    }
    path.ok_or_else(|| "missing file path\nusage: my-emacs [--init <path>] <file>".to_owned())
}
