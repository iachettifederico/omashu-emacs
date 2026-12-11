//! Dired directory-listing support (milestone 7, T3).

use std::{
    io::Read,
    path::PathBuf,
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};

use crate::buffer::Buffer;

/// A listing entry retained separately from its rendered line for later Dired commands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub target: Option<String>,
    line: String,
}

/// The state and two display forms of a Dired directory buffer.
#[derive(Clone, Debug)]
pub struct Listing {
    pub directory: PathBuf,
    pub entries: Vec<Entry>,
    omit: bool,
    details_shown: bool,
}

const LS_TIMEOUT: Duration = Duration::from_secs(5);

/// Runs the user's Dired `ls` command and retains each parsed entry.
///
/// Stdout is drained concurrently with the child: waiting before reading can deadlock when a
/// large directory fills the pipe. The timeout covers output completion and always reaps a child
/// that is killed for exceeding it.
pub fn read_directory(directory: PathBuf, omit: bool) -> Result<Listing, String> {
    let mut child = Command::new("ls")
        .args(["-aBhl", "--group-directories-first"])
        .arg(&directory)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("could not list {}: {error}", directory.display()))?;
    let mut stdout = child.stdout.take().expect("stdout is piped");
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut bytes = Vec::new();
        let result = stdout.read_to_end(&mut bytes).map(|_| bytes);
        let _ = sender.send(result);
    });
    let bytes = match receiver.recv_timeout(LS_TIMEOUT) {
        Ok(Ok(bytes)) => bytes,
        Ok(Err(error)) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("could not read directory listing: {error}"));
        }
        Err(mpsc::RecvTimeoutError::Timeout) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err("directory listing timed out".into());
        }
        Err(error) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("directory listing worker failed: {error}"));
        }
    };
    let status = child.wait().map_err(|error| format!("could not wait for directory listing: {error}"))?;
    if !status.success() { return Err(format!("could not list {}", directory.display())); }
    let entries = String::from_utf8_lossy(&bytes).lines().filter_map(parse_listing_line).collect();
    Ok(Listing { directory, entries, omit, details_shown: false })
}

/// Parses one GNU `ls -l` record. The first eight whitespace-delimited fields are metadata;
/// the untouched remainder is the file name, so names can contain spaces and Unicode. Symlink
/// targets are split only on the delimiter emitted by `ls` (`" -> "`).
pub fn parse_listing_line(line: &str) -> Option<Entry> {
    if line.starts_with("total ") { return None; }
    let mut remainder = line;
    for _ in 0..8 {
        let end = remainder.find(char::is_whitespace)?;
        remainder = remainder[end..].trim_start_matches(char::is_whitespace);
    }
    (!remainder.is_empty()).then(|| {
        let (name, target) = remainder.split_once(" -> ").map_or((remainder, None), |(name, target)| (name, Some(target.to_owned())));
        Entry { name: name.to_owned(), target, line: line.to_owned() }
    })
}

impl Listing {
    pub fn toggle_details(&mut self) { self.details_shown = !self.details_shown; }

    pub fn buffer_name(&self) -> String {
        self.directory.file_name().filter(|name| !name.is_empty()).map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.directory.display().to_string())
    }

    /// Materializes the currently visible form. Hidden details are not buffer text, so rendering,
    /// point offsets, and columns all share the same character coordinates.
    pub fn to_buffer(&self) -> Result<Buffer, String> {
        let mut text = format!("  {}:\n", self.directory.display());
        let mut point = None;
        for entry in self.entries.iter().filter(|entry| !self.omit || !omitted(&entry.name)) {
            let start = text.chars().count();
            if self.details_shown {
                text.push_str("  ");
                text.push_str(&entry.line);
            } else {
                text.push_str("  ");
                text.push_str(&entry.name);
                if entry.target.is_some() { text.push_str(" -> "); }
            }
            text.push('\n');
            if point.is_none() && entry.name != "." && entry.name != ".." {
                point = Some(start + 2 + if self.details_shown { entry.line.find(&entry.name).unwrap_or(0) } else { 0 });
            }
        }
        let mut buffer = Buffer::new();
        buffer.insert_str(&text);
        buffer.set_point(point.unwrap_or(0))?;
        buffer.set_mode_name("dired-mode");
        buffer.set_read_only(true);
        Ok(buffer)
    }
}

fn omitted(name: &str) -> bool {
    name == "." || name.starts_with('#') || name.starts_with(".#") || (name.starts_with('.') && name != "..")
}
