//! Per-buffer branching undo history.
//!
//! History is deliberately in-memory only.  Each node records one editor command
//! as reversible text changes; selecting a child after an undo preserves sibling
//! branches rather than discarding them.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize)]
pub enum Change {
    Insert { at: usize, text: String },
    Delete { at: usize, text: String },
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct Node {
    pub(crate) parent: Option<usize>,
    pub(crate) children: Vec<usize>,
    pub(crate) changes: Vec<Change>,
    pub(crate) point: usize,
}

/// The undo tree for one buffer. Node zero is the immutable initial state.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct UndoHistory {
    pub(crate) nodes: Vec<Node>,
    pub(crate) current: usize,
}

impl UndoHistory {
    pub fn new() -> Self {
        Self { nodes: vec![Node { parent: None, children: Vec::new(), changes: Vec::new(), point: 0 }], current: 0 }
    }

    /// Adds a command group, or extends the current self-insert group.
    pub fn record(&mut self, changes: Vec<Change>, point: usize, amalgamate: bool) {
        if changes.is_empty() { return; }
        if amalgamate && self.current != 0 && self.nodes[self.current].children.is_empty() {
            // undo-tree's command-loop boundaries make its nominal 20-character
            // limit split the recorded 45-character run as 21, 21, and 3.
            let inserted = self.nodes[self.current].changes.iter().map(|change| match change {
                Change::Insert { text, .. } => text.chars().count(),
                Change::Delete { .. } => 0,
            }).sum::<usize>();
            if inserted < 21 {
                self.nodes[self.current].changes.extend(changes);
                return;
            }
        }
        let parent = self.current;
        let node = self.nodes.len();
        self.nodes.push(Node { parent: Some(parent), children: Vec::new(), changes, point });
        self.nodes[parent].children.push(node);
        self.current = node;
    }

    pub fn undo(&mut self) -> Result<(Vec<Change>, usize), String> {
        let Some(parent) = self.nodes[self.current].parent else {
            return Err("No further undo information".into());
        };
        let changes = self.nodes[self.current].changes.clone();
        let point = self.nodes[self.current].point;
        self.current = parent;
        Ok((changes, point))
    }

    /// Removes the latest change from the current group without moving its undo node.
    /// Multiple-cursors installs cursor-state undo entries around each fake command, so one
    /// undo can reverse the final fake edit while retaining the real cursor's edit in the group.
    pub fn undo_last_change(&mut self) -> Result<Change, String> {
        self.nodes[self.current].changes.pop().ok_or_else(|| "No further undo information".into())
    }

    pub fn redo(&mut self) -> Result<(Vec<Change>, usize), String> {
        let Some(&child) = self.nodes[self.current].children.last() else {
            return Err("No further redo information".into());
        };
        self.current = child;
        let node = &self.nodes[child];
        Ok((node.changes.clone(), node.point))
    }

    /// Checks that deserialized history can replay safely against `contents`.
    pub(crate) fn is_valid_for_contents(&self, contents: &str) -> bool {
        if self.nodes.is_empty() || self.current >= self.nodes.len() || self.nodes[0].parent.is_some() { return false; }
        let mut root = contents.chars().collect::<Vec<_>>();
        let mut node = self.current;
        while node != 0 {
            let entry = &self.nodes[node];
            let Some(parent) = entry.parent.filter(|parent| *parent < self.nodes.len()) else { return false; };
            if !self.nodes[parent].children.contains(&node) || !reverse_changes(&mut root, &entry.changes) { return false; }
            node = parent;
        }
        let mut seen = vec![false; self.nodes.len()];
        validate_subtree(self, 0, &root, &mut seen) && seen.into_iter().all(|visited| visited)
    }
}

fn reverse_changes(text: &mut Vec<char>, changes: &[Change]) -> bool {
    for change in changes.iter().rev() {
        match change {
            Change::Insert { at, text: inserted } => {
                let length = inserted.chars().count();
                if *at + length > text.len() || text[*at..*at + length].iter().collect::<String>() != *inserted { return false; }
                text.drain(*at..*at + length);
            }
            Change::Delete { at, text: deleted } => {
                if *at > text.len() { return false; }
                text.splice(*at..*at, deleted.chars());
            }
        }
    }
    true
}

fn validate_subtree(history: &UndoHistory, index: usize, contents: &[char], seen: &mut [bool]) -> bool {
    if seen[index] { return false; }
    seen[index] = true;
    let node = &history.nodes[index];
    if node.point > contents.len() { return false; }
    for &child in &node.children {
        if child >= history.nodes.len() || history.nodes[child].parent != Some(index) { return false; }
        let mut child_contents = contents.to_vec();
        if !forward_changes(&mut child_contents, &history.nodes[child].changes)
            || !validate_subtree(history, child, &child_contents, seen) { return false; }
    }
    true
}

fn forward_changes(text: &mut Vec<char>, changes: &[Change]) -> bool {
    for change in changes {
        match change {
            Change::Insert { at, text: inserted } if *at <= text.len() => { text.splice(*at..*at, inserted.chars()); }
            Change::Delete { at, text: deleted } => {
                let length = deleted.chars().count();
                if *at + length > text.len() || text[*at..*at + length].iter().collect::<String>() != *deleted { return false; }
                text.drain(*at..*at + length);
            }
            _ => return false,
        };
    }
    true
}

impl Default for UndoHistory {
    fn default() -> Self { Self::new() }
}
