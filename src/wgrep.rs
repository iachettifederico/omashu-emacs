//! Writable regions and optimistic edit tracking for `grep-mode` exports.

use std::{collections::HashMap, path::PathBuf};

use crate::buffer::Buffer;

#[derive(Clone, Debug)]
pub(crate) struct Edit {
    pub(crate) path: PathBuf,
    /// The grep-relative path used in user-facing rejection messages.
    pub(crate) name: String,
    pub(crate) line: usize,
    pub(crate) old: String,
    pub(crate) new: Option<String>,
    /// Two result rows name this line but request different replacements.
    pub(crate) conflict: bool,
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

    /// Produces one change per disk line.  Identical duplicate grep rows are applied
    /// once; differing duplicate rows are retained as one explicit conflict.
    pub(crate) fn edits(&self, buffer: &Buffer, directory: &std::path::Path) -> Vec<Edit> {
        let mut changes: Vec<Edit> = Vec::new();
        for text in buffer.contents().split_terminator('\n') {
            let Some((path, line)) = crate::ripgrep::selection(text) else { continue; };
            let prefix = format!("{path}:{line}:");
            let Some(new) = text.strip_prefix(&prefix).map(str::to_owned) else { continue; };
            let old_line = self.original.split_terminator('\n').find_map(|old| {
                (crate::ripgrep::selection(old) == Some((path, line)))
                    .then(|| old.strip_prefix(&prefix).unwrap_or_default().to_owned())
            });
            let Some(old) = old_line else { continue; };
            if new == old { continue; }
            let candidate = Edit { path: directory.join(path), name: path.to_owned(), line, old, new: (!new.is_empty()).then_some(new), conflict: false };
            if let Some(existing) = changes.iter_mut().find(|edit| edit.path == candidate.path && edit.line == candidate.line) {
                if existing.new != candidate.new { existing.conflict = true; }
            } else {
                changes.push(candidate);
            }
        }
        changes
    }

    /// Makes successfully written result rows inert while keeping rejected rows
    /// editable for a later retry or abort.
    pub(crate) fn mark_applied(&mut self, applied: &[(String, usize)], contents: &str) {
        let replacements: HashMap<_, _> = contents.split_terminator('\n').filter_map(|text| {
            let (path, line) = crate::ripgrep::selection(text)?;
            applied.contains(&(path.to_owned(), line)).then(|| ((path.to_owned(), line), text.to_owned()))
        }).collect();
        if replacements.is_empty() { return; }
        self.original = self.original.split_inclusive('\n').map(|line| {
            let text = line.strip_suffix('\n').unwrap_or(line);
            let Some((path, number)) = crate::ripgrep::selection(text) else { return line.to_owned(); };
            replacements.get(&(path.to_owned(), number)).map_or_else(|| line.to_owned(), |replacement| {
                if line.ends_with('\n') { format!("{replacement}\n") } else { replacement.clone() }
            })
        }).collect();
    }
}
