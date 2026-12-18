//! Writable regions and optimistic edit tracking for `grep-mode` exports.

use std::path::PathBuf;

use crate::buffer::Buffer;

#[derive(Clone, Debug)]
pub(crate) struct Edit {
    pub(crate) path: PathBuf,
    pub(crate) line: usize,
    pub(crate) old: String,
    pub(crate) new: Option<String>,
}

pub(crate) struct Session {
    original: String,
}

impl Session {
    pub(crate) fn new(buffer: &Buffer) -> Self { Self { original: buffer.contents() } }

    pub(crate) fn original(&self) -> &str { &self.original }

    /// Content after `file:line:` is writable; headers, prefixes, and line feeds are not.
    pub(crate) fn editable_at(&self, buffer: &Buffer, point: usize) -> bool {
        let Ok(line) = buffer.line_index_at(point) else { return false; };
        let Some(text) = buffer.line_text(line) else { return false; };
        let Some((path, number)) = crate::ripgrep::selection(&text) else { return false; };
        let prefix = format!("{path}:{number}:").chars().count();
        let start = buffer.line_start(line).unwrap_or(0);
        let end = start + text.chars().count();
        point >= start + prefix && point <= end
    }

    pub(crate) fn deletion_at_point(&self, buffer: &Buffer) -> Option<(usize, usize)> {
        let line = buffer.point().0;
        let text = buffer.line_text(line)?;
        crate::ripgrep::selection(&text)?;
        Some((buffer.line_start(line)?, buffer.line_after(line)?))
    }

    pub(crate) fn edits(&self, buffer: &Buffer, directory: &std::path::Path) -> Vec<Edit> {
        buffer.contents().lines().filter_map(|text| {
            let (path, line) = crate::ripgrep::selection(text)?;
            let prefix = format!("{path}:{line}:");
            let new = text.strip_prefix(&prefix)?.to_owned();
            let old_line = self.original.lines().find_map(|old| {
                (crate::ripgrep::selection(old) == Some((path, line)))
                    .then(|| old.strip_prefix(&prefix).unwrap_or_default().to_owned())
            })?;
            (new != old_line).then(|| Edit { path: directory.join(path), line, old: old_line, new: (!new.is_empty()).then_some(new) })
        }).collect()
    }
}
