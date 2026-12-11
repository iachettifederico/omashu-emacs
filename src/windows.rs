//! Frame-level window tree.
//!
//! Coordinates use the terminal-frame convention from `fixtures/windows.json`:
//! the ordinary-window root is `[0, 1, 80, 24]`.  Row zero is the terminal menu
//! bar, so window edges are compared directly with the recordings.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis { Horizontal, Vertical }

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowSnapshot {
    pub buffer: String,
    pub edges: [usize; 4],
    pub selected: bool,
    pub point: usize,
    pub top_line: usize,
}

#[derive(Clone)]
struct Leaf { id: usize, buffer: String, point: usize, top_line: usize }
#[derive(Clone)]
enum Node { Leaf(Leaf), Split { axis: Axis, first: usize, left: Box<Node>, right: Box<Node> } }

/// A tree of ordinary windows. `first` is the first child's whole-cell extent;
/// splitting an odd extent gives the extra cell to that first (selected) child.
pub struct Windows { root: Node, selected: usize, next_id: usize }

impl Windows {
    pub fn new(buffer: impl Into<String>, point: usize) -> Self {
        Self { root: Node::Leaf(Leaf { id: 0, buffer: buffer.into(), point, top_line: 0 }), selected: 0, next_id: 1 }
    }

    pub fn selected_buffer(&self) -> &str { self.leaf(self.selected).expect("selected leaf exists").buffer.as_str() }
    pub fn selected_point(&self) -> usize { self.leaf(self.selected).expect("selected leaf exists").point }
    pub fn save_selected_point(&mut self, point: usize) { self.leaf_mut(self.selected).expect("selected leaf exists").point = point; }
    pub fn set_selected_buffer(&mut self, buffer: impl Into<String>, point: usize) {
        let leaf = self.leaf_mut(self.selected).expect("selected leaf exists");
        leaf.buffer = buffer.into(); leaf.point = point; leaf.top_line = 0;
    }

    pub fn split_selected(&mut self, axis: Axis, width: usize, height: usize) {
        let edges = Self::edges_of(&self.root, self.selected, [0, 1, width, height]).expect("selected leaf exists");
        let extent = match axis { Axis::Vertical => edges[2] - edges[0], Axis::Horizontal => edges[3] - edges[1] };
        let first = extent.div_ceil(2);
        let id = self.next_id; self.next_id += 1;
        let new_leaf = { let old = self.leaf(self.selected).expect("selected leaf exists"); Leaf { id, buffer: old.buffer.clone(), point: old.point, top_line: old.top_line } };
        Self::split_leaf(&mut self.root, self.selected, axis, first, &new_leaf);
    }

    pub fn other_window(&mut self) {
        let ids = self.ids();
        let index = ids.iter().position(|id| *id == self.selected).expect("selected leaf listed");
        self.selected = ids[(index + 1) % ids.len()];
    }

    pub fn delete_selected(&mut self) -> Result<(), String> {
        if self.ids().len() == 1 { return Err("Attempt to delete minibuffer or sole ordinary window".into()); }
        let selected = self.selected;
        self.selected = Self::delete_leaf(&mut self.root, selected).expect("selected leaf is removable");
        Ok(())
    }

    pub fn delete_other_windows(&mut self) {
        let leaf = self.leaf(self.selected).expect("selected leaf exists").clone();
        self.root = Node::Leaf(leaf);
    }

    pub fn snapshots(&self, width: usize, bottom: usize) -> Vec<WindowSnapshot> {
        let mut out = Vec::new();
        Self::collect(&self.root, [0, 1, width, bottom], self.selected, &mut out);
        out
    }

    fn collect(node: &Node, edges: [usize; 4], selected: usize, out: &mut Vec<WindowSnapshot>) {
        match node {
            Node::Leaf(leaf) => out.push(WindowSnapshot { buffer: leaf.buffer.clone(), edges, selected: leaf.id == selected, point: leaf.point + 1, top_line: leaf.top_line }),
            Node::Split { axis, first, left, right } => {
                let mut right_edges = edges;
                match axis { Axis::Vertical => { right_edges[0] += first; let mut left_edges = edges; left_edges[2] = right_edges[0]; Self::collect(left, left_edges, selected, out); }
                    Axis::Horizontal => { right_edges[1] += first; let mut left_edges = edges; left_edges[3] = right_edges[1]; Self::collect(left, left_edges, selected, out); } }
                Self::collect(right, right_edges, selected, out);
            }
        }
    }

    fn edges_of(node: &Node, id: usize, edges: [usize; 4]) -> Option<[usize; 4]> { match node {
        Node::Leaf(leaf) => (leaf.id == id).then_some(edges),
        Node::Split { axis, first, left, right } => {
            let mut second = edges; let mut first_edges = edges;
            match axis { Axis::Vertical => { second[0] += first; first_edges[2] = second[0]; }
                Axis::Horizontal => { second[1] += first; first_edges[3] = second[1]; } }
            Self::edges_of(left, id, first_edges).or_else(|| Self::edges_of(right, id, second))
        }
    } }

    fn ids(&self) -> Vec<usize> { let mut ids = Vec::new(); Self::collect_ids(&self.root, &mut ids); ids }
    fn collect_ids(node: &Node, ids: &mut Vec<usize>) { match node { Node::Leaf(leaf) => ids.push(leaf.id), Node::Split { left, right, .. } => { Self::collect_ids(left, ids); Self::collect_ids(right, ids); } } }
    fn leaf(&self, id: usize) -> Option<&Leaf> { Self::find(&self.root, id) }
    fn leaf_mut(&mut self, id: usize) -> Option<&mut Leaf> { Self::find_mut(&mut self.root, id) }
    fn find(node: &Node, id: usize) -> Option<&Leaf> { match node { Node::Leaf(leaf) if leaf.id == id => Some(leaf), Node::Leaf(_) => None, Node::Split { left, right, .. } => Self::find(left, id).or_else(|| Self::find(right, id)) } }
    fn find_mut(node: &mut Node, id: usize) -> Option<&mut Leaf> { match node { Node::Leaf(leaf) if leaf.id == id => Some(leaf), Node::Leaf(_) => None, Node::Split { left, right, .. } => Self::find_mut(left, id).or_else(|| Self::find_mut(right, id)) } }
    fn split_leaf(node: &mut Node, id: usize, axis: Axis, first: usize, new_leaf: &Leaf) -> bool { match node { Node::Leaf(leaf) if leaf.id == id => { let old = leaf.clone(); *node = Node::Split { axis, first, left: Box::new(Node::Leaf(old)), right: Box::new(Node::Leaf(new_leaf.clone())) }; true }, Node::Leaf(_) => false, Node::Split { left, right, .. } => Self::split_leaf(left, id, axis, first, new_leaf) || Self::split_leaf(right, id, axis, first, new_leaf) } }
    /// Removes `id` and returns the leaf Emacs selects: the adjacent sibling.
    /// A nested split is collapsed in place, preserving its ancestor's geometry.
    fn delete_leaf(node: &mut Node, id: usize) -> Option<usize> { match node {
        Node::Leaf(_) => None,
        Node::Split { left, right, .. } => {
            if matches!(left.as_ref(), Node::Leaf(Leaf { id: found, .. }) if *found == id) {
                let replacement = std::mem::replace(&mut **right, Node::Leaf(Leaf { id: usize::MAX, buffer: String::new(), point: 0, top_line: 0 }));
                let selected = Self::first_id(&replacement); *node = replacement; return Some(selected);
            }
            if matches!(right.as_ref(), Node::Leaf(Leaf { id: found, .. }) if *found == id) {
                let replacement = std::mem::replace(&mut **left, Node::Leaf(Leaf { id: usize::MAX, buffer: String::new(), point: 0, top_line: 0 }));
                let selected = Self::first_id(&replacement); *node = replacement; return Some(selected);
            }
            Self::delete_leaf(left, id).or_else(|| Self::delete_leaf(right, id))
        }
    } }
    fn first_id(node: &Node) -> usize { match node { Node::Leaf(leaf) => leaf.id, Node::Split { left, .. } => Self::first_id(left) } }
}
