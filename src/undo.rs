//! Per-buffer branching undo history.
//!
//! History is deliberately in-memory only.  Each node records one editor command
//! as reversible text changes; selecting a child after an undo preserves sibling
//! branches rather than discarding them.

#[derive(Clone, Debug)]
pub enum Change {
    Insert { at: usize, text: String },
    Delete { at: usize, text: String },
}

#[derive(Debug)]
struct Node {
    parent: Option<usize>,
    children: Vec<usize>,
    changes: Vec<Change>,
    point: usize,
}

/// The undo tree for one buffer. Node zero is the immutable initial state.
#[derive(Debug)]
pub struct UndoHistory {
    nodes: Vec<Node>,
    current: usize,
}

impl UndoHistory {
    pub fn new() -> Self {
        Self { nodes: vec![Node { parent: None, children: Vec::new(), changes: Vec::new(), point: 0 }], current: 0 }
    }

    /// Adds a command group, or extends the current self-insert group.
    pub fn record(&mut self, changes: Vec<Change>, point: usize, amalgamate: bool) {
        if changes.is_empty() { return; }
        if amalgamate && self.current != 0 && self.nodes[self.current].children.is_empty() {
            self.nodes[self.current].changes.extend(changes);
            return;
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
}

impl Default for UndoHistory {
    fn default() -> Self { Self::new() }
}
