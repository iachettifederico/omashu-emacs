//! Frame-level window tree.
//!
//! Coordinates use terminal-frame cells.  The root starts below the menu bar,
//! at `[0, 1, columns, lines]`.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis { Horizontal, Vertical }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction { Left, Right, Up, Down }

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowSnapshot {
    pub id: usize,
    pub buffer: String,
    pub edges: [usize; 4],
    pub selected: bool,
    pub point: usize,
    pub top_line: usize,
    pub hscroll: usize,
    /// First visible wrapped screen row within `top_line`.
    pub wrap_row: usize,
    /// Unicode-scalar offset of that row within `top_line`, retained so a
    /// renderer can request only its visible rope slice.
    pub wrap_source: usize,
}

#[derive(Clone)]
struct Leaf { id: usize, buffer: String, point: usize, top_line: usize, hscroll: usize, wrap_row: usize, wrap_source: usize }
#[derive(Clone)]
enum Node {
    Leaf(Leaf),
    // `first / extent` records the split proportion at the time it was made.
    // Rendering scales it to the requested frame rather than assuming 80x24.
    Split { axis: Axis, first: usize, extent: usize, left: Box<Node>, right: Box<Node> },
}

#[derive(Clone)]
pub struct Windows { root: Node, selected: usize, next_id: usize }

impl Windows {
    pub const MIN_WIDTH: usize = 10;
    pub const MIN_HEIGHT: usize = 4;

    pub fn new(buffer: impl Into<String>, point: usize) -> Self {
        Self { root: Node::Leaf(Leaf { id: 0, buffer: buffer.into(), point, top_line: 0, hscroll: 0, wrap_row: 0, wrap_source: 0 }), selected: 0, next_id: 1 }
    }

    pub fn selected_buffer(&self) -> &str { self.leaf(self.selected).expect("selected leaf exists").buffer.as_str() }
    pub fn selected_point(&self) -> usize { self.leaf(self.selected).expect("selected leaf exists").point }
    pub fn save_selected_point(&mut self, point: usize) { self.leaf_mut(self.selected).expect("selected leaf exists").point = point; }
    pub fn set_selected_buffer(&mut self, buffer: impl Into<String>, point: usize) {
        let leaf = self.leaf_mut(self.selected).expect("selected leaf exists");
        leaf.buffer = buffer.into(); leaf.point = point; leaf.top_line = 0; leaf.wrap_row = 0; leaf.wrap_source = 0;
    }

    /// Renames every window which displays a buffer, preserving its per-window view.
    pub fn rename_buffer(&mut self, old: &str, new: &str) { Self::rename_buffer_in(&mut self.root, old, new); }

    pub fn split_selected(&mut self, axis: Axis, width: usize, height: usize) -> Result<(), String> {
        let edges = Self::edges_of(&self.root, self.selected, [0, 1, width, height]).expect("selected leaf exists");
        let extent = match axis { Axis::Vertical => edges[2] - edges[0], Axis::Horizontal => edges[3] - edges[1] };
        let minimum = match axis { Axis::Vertical => Self::MIN_WIDTH, Axis::Horizontal => Self::MIN_HEIGHT };
        if extent < minimum * 2 { return Err("Window is too small for splitting".into()); }
        let first = extent.div_ceil(2);
        let id = self.next_id; self.next_id += 1;
        let new_leaf = { let old = self.leaf(self.selected).expect("selected leaf exists"); Leaf { id, buffer: old.buffer.clone(), point: old.point, top_line: old.top_line, hscroll: old.hscroll, wrap_row: old.wrap_row, wrap_source: old.wrap_source } };
        Self::split_leaf(&mut self.root, self.selected, axis, first, extent, &new_leaf);
        Ok(())
    }

    pub fn other_window(&mut self) {
        let ids = self.ids();
        let index = ids.iter().position(|id| *id == self.selected).expect("selected leaf listed");
        self.selected = ids[(index + 1) % ids.len()];
    }

    /// Selects a leaf identified by a rendered window layout.
    pub fn select(&mut self, id: usize) -> bool {
        if self.leaf(id).is_none() { return false; }
        self.selected = id;
        true
    }

    /// Selects the neighbour sharing the requested edge at the cursor's
    /// orthogonal frame coordinate, matching windmove's point-based choice.
    pub fn move_in_direction(&mut self, direction: Direction, width: usize, height: usize, point_coordinate: usize) -> Result<(), String> {
        let windows = self.snapshots(width, height);
        let selected = windows.iter().find(|window| window.selected).expect("selected snapshot exists");
        let [left, top, right, bottom] = selected.edges;
        let target = windows.iter().find(|candidate| match direction {
            Direction::Left => candidate.edges[2] == left && candidate.edges[1] <= point_coordinate && point_coordinate < candidate.edges[3],
            Direction::Right => candidate.edges[0] == right && candidate.edges[1] <= point_coordinate && point_coordinate < candidate.edges[3],
            Direction::Up => candidate.edges[3] == top && candidate.edges[0] <= point_coordinate && point_coordinate < candidate.edges[2],
            Direction::Down => candidate.edges[1] == bottom && candidate.edges[0] <= point_coordinate && point_coordinate < candidate.edges[2],
        });
        if let Some(target) = target {
            self.selected = self.ids().into_iter().zip(self.snapshots(width, height)).find_map(|(id, snapshot)| (snapshot.edges == target.edges).then_some(id)).expect("target leaf exists");
            Ok(())
        } else {
            let name = match direction { Direction::Left => "left", Direction::Right => "right", Direction::Up => "up", Direction::Down => "down" };
            Err(format!("No window {name} from selected window"))
        }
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

    /// Restores a previously captured frame configuration, including selected window.
    pub fn restore(&mut self, configuration: Windows) { *self = configuration; }

    pub fn balance(&mut self, width: usize, height: usize) { Self::balance_node(&mut self.root, [0, 1, width, height]); }

    pub fn snapshots(&self, width: usize, bottom: usize) -> Vec<WindowSnapshot> {
        let mut out = Vec::new();
        Self::collect(&self.root, [0, 1, width, bottom], self.selected, &mut out);
        out
    }

    /// Returns the normal layout with mini-window growth removed from only the
    /// bottom-most ordinary windows.  Emacs resizes the root window from its
    /// bottom edge; it does not recompute the proportions of prior splits.
    pub fn snapshots_with_bottom_shrink(&self, width: usize, bottom: usize, shrink: usize) -> Vec<WindowSnapshot> {
        let mut snapshots = self.snapshots(width, bottom);
        for snapshot in &mut snapshots {
            if snapshot.edges[3] == bottom {
                snapshot.edges[3] = snapshot.edges[3].saturating_sub(shrink);
            }
        }
        snapshots
    }

    /// Updates one leaf's retained first visible line after front-end layout.
    pub fn set_top_line(&mut self, id: usize, top_line: usize) {
        let leaf = self.leaf_mut(id).expect("window leaf exists");
        leaf.top_line = top_line;
        leaf.wrap_row = 0;
        leaf.wrap_source = 0;
    }
    /// Retains the first logical line and its wrapped-row offset together.
    pub fn set_top_screen_row(&mut self, id: usize, top_line: usize, wrap_row: usize) {
        // The redraw path updates the same retained row after materializing its
        // bounded source slice. Preserve that known source boundary; callers
        // that move to another row provide a replacement through the source
        // variant below.
        let leaf = self.leaf_mut(id).expect("window leaf exists");
        leaf.top_line = top_line;
        leaf.wrap_row = wrap_row;
    }
    /// Retains a known scalar boundary for the first visual row.
    pub fn set_top_screen_row_source(&mut self, id: usize, top_line: usize, wrap_row: usize, wrap_source: usize) {
        let leaf = self.leaf_mut(id).expect("window leaf exists");
        leaf.top_line = top_line;
        leaf.wrap_row = wrap_row;
        leaf.wrap_source = wrap_source;
    }
    pub fn set_hscroll(&mut self, id: usize, hscroll: usize) { self.leaf_mut(id).expect("window leaf exists").hscroll = hscroll; }
    pub fn window_hscroll(&self, id: usize) -> usize { self.leaf(id).expect("window leaf exists").hscroll }

    /// Moves the split boundary at `boundary` in frame-cell coordinates while preserving
    /// Emacs's minimum child sizes. Returns false when no matching boundary exists.
    pub fn resize_boundary(&mut self, axis: Axis, boundary: usize, desired: usize, width: usize, height: usize) -> bool {
        Self::resize_boundary_in(&mut self.root, [0, 1, width, height], axis, boundary, desired)
    }

    fn resize_boundary_in(node: &mut Node, edges: [usize; 4], axis: Axis, boundary: usize, desired: usize) -> bool {
        let Node::Split { axis: split_axis, first, extent, left, right } = node else { return false; };
        let actual = match split_axis { Axis::Vertical => edges[2] - edges[0], Axis::Horizontal => edges[3] - edges[1] };
        let cut = Self::scaled_first(*first, *extent, actual);
        if *split_axis == axis && match axis { Axis::Vertical => edges[0] + cut == boundary, Axis::Horizontal => edges[1] + cut == boundary } {
            let left_minimum = Self::minimum_extent(left, axis);
            let right_minimum = Self::minimum_extent(right, axis);
            // A shrunken frame may not have enough room for both subtrees.  Keep the
            // retained split unchanged rather than constructing an invalid clamp range.
            if actual < left_minimum.saturating_add(right_minimum) { return false; }
            let wanted = match axis { Axis::Vertical => desired.saturating_sub(edges[0]), Axis::Horizontal => desired.saturating_sub(edges[1]) };
            *first = wanted.clamp(left_minimum, actual - right_minimum);
            *extent = actual;
            return true;
        }
        let mut second = edges;
        let mut first_edges = edges;
        match split_axis { Axis::Vertical => { second[0] += cut; first_edges[2] = second[0]; } Axis::Horizontal => { second[1] += cut; first_edges[3] = second[1]; } }
        Self::resize_boundary_in(left, first_edges, axis, boundary, desired)
            || Self::resize_boundary_in(right, second, axis, boundary, desired)
    }

    fn scaled_first(first: usize, extent: usize, actual: usize) -> usize {
        (first * actual + extent / 2) / extent
    }
    /// Minimum extent of a subtree along `axis`: parallel nested splits reserve
    /// one minimum per leaf, while an orthogonal split occupies one shared slot.
    fn minimum_extent(node: &Node, axis: Axis) -> usize {
        let minimum = match axis { Axis::Vertical => Self::MIN_WIDTH, Axis::Horizontal => Self::MIN_HEIGHT };
        Self::axis_weight(node, axis) * minimum
    }
    fn collect(node: &Node, edges: [usize; 4], selected: usize, out: &mut Vec<WindowSnapshot>) {
        match node {
            Node::Leaf(leaf) => out.push(WindowSnapshot { id: leaf.id, buffer: leaf.buffer.clone(), edges, selected: leaf.id == selected, point: leaf.point + 1, top_line: leaf.top_line, hscroll: leaf.hscroll, wrap_row: leaf.wrap_row, wrap_source: leaf.wrap_source }),
            Node::Split { axis, first, extent, left, right } => {
                let cut = Self::scaled_first(*first, *extent, match axis { Axis::Vertical => edges[2] - edges[0], Axis::Horizontal => edges[3] - edges[1] });
                let mut second = edges; let mut first_edges = edges;
                match axis { Axis::Vertical => { second[0] += cut; first_edges[2] = second[0]; } Axis::Horizontal => { second[1] += cut; first_edges[3] = second[1]; } }
                Self::collect(left, first_edges, selected, out); Self::collect(right, second, selected, out);
            }
        }
    }
    fn edges_of(node: &Node, id: usize, edges: [usize; 4]) -> Option<[usize; 4]> { match node {
        Node::Leaf(leaf) => (leaf.id == id).then_some(edges),
        Node::Split { axis, first, extent, left, right } => {
            let cut = Self::scaled_first(*first, *extent, match axis { Axis::Vertical => edges[2] - edges[0], Axis::Horizontal => edges[3] - edges[1] });
            let mut second = edges; let mut first_edges = edges;
            match axis { Axis::Vertical => { second[0] += cut; first_edges[2] = second[0]; } Axis::Horizontal => { second[1] += cut; first_edges[3] = second[1]; } }
            Self::edges_of(left, id, first_edges).or_else(|| Self::edges_of(right, id, second))
        }
    } }
    fn balance_node(node: &mut Node, edges: [usize; 4]) { if let Node::Split { axis, first, extent, left, right } = node {
        let actual = match axis { Axis::Vertical => edges[2] - edges[0], Axis::Horizontal => edges[3] - edges[1] };
        // Emacs balances each combination: same-direction splits form one row/column of
        // equal windows, and a nested split in the other direction counts as one window.
        let left_count = Self::axis_weight(left, *axis); let total = left_count + Self::axis_weight(right, *axis);
        let cut = (actual * left_count).div_ceil(total);
        *first = cut; *extent = actual;
        let mut second = edges; let mut first_edges = edges;
        match axis { Axis::Vertical => { second[0] += cut; first_edges[2] = second[0]; } Axis::Horizontal => { second[1] += cut; first_edges[3] = second[1]; } }
        Self::balance_node(left, first_edges); Self::balance_node(right, second);
    } }
    /// Number of equal slots `node` takes in a combination along `axis`.
    fn axis_weight(node: &Node, axis: Axis) -> usize {
        match node {
            Node::Split { axis: split_axis, left, right, .. } if *split_axis == axis => Self::axis_weight(left, axis) + Self::axis_weight(right, axis),
            _ => 1,
        }
    }
    fn rename_buffer_in(node: &mut Node, old: &str, new: &str) { match node {
        Node::Leaf(leaf) => if leaf.buffer == old { leaf.buffer = new.to_owned(); },
        Node::Split { left, right, .. } => { Self::rename_buffer_in(left, old, new); Self::rename_buffer_in(right, old, new); }
    } }
    fn ids(&self) -> Vec<usize> { let mut ids = Vec::new(); Self::collect_ids(&self.root, &mut ids); ids }
    fn collect_ids(node: &Node, ids: &mut Vec<usize>) { match node { Node::Leaf(leaf) => ids.push(leaf.id), Node::Split { left, right, .. } => { Self::collect_ids(left, ids); Self::collect_ids(right, ids); } } }
    fn leaf(&self, id: usize) -> Option<&Leaf> { Self::find(&self.root, id) }
    fn leaf_mut(&mut self, id: usize) -> Option<&mut Leaf> { Self::find_mut(&mut self.root, id) }
    fn find(node: &Node, id: usize) -> Option<&Leaf> { match node { Node::Leaf(leaf) if leaf.id == id => Some(leaf), Node::Leaf(_) => None, Node::Split { left, right, .. } => Self::find(left, id).or_else(|| Self::find(right, id)) } }
    fn find_mut(node: &mut Node, id: usize) -> Option<&mut Leaf> { match node { Node::Leaf(leaf) if leaf.id == id => Some(leaf), Node::Leaf(_) => None, Node::Split { left, right, .. } => Self::find_mut(left, id).or_else(|| Self::find_mut(right, id)) } }
    fn split_leaf(node: &mut Node, id: usize, axis: Axis, first: usize, extent: usize, new_leaf: &Leaf) -> bool { match node { Node::Leaf(leaf) if leaf.id == id => { let old = leaf.clone(); *node = Node::Split { axis, first, extent, left: Box::new(Node::Leaf(old)), right: Box::new(Node::Leaf(new_leaf.clone())) }; true }, Node::Leaf(_) => false, Node::Split { left, right, .. } => Self::split_leaf(left, id, axis, first, extent, new_leaf) || Self::split_leaf(right, id, axis, first, extent, new_leaf) } }
    fn delete_leaf(node: &mut Node, id: usize) -> Option<usize> { match node { Node::Leaf(_) => None, Node::Split { left, right, .. } => {
        if matches!(left.as_ref(), Node::Leaf(Leaf { id: found, .. }) if *found == id) { let replacement = std::mem::replace(&mut **right, Node::Leaf(Leaf { id: usize::MAX, buffer: String::new(), point: 0, top_line: 0, hscroll: 0, wrap_row: 0, wrap_source: 0 })); let selected = Self::first_id(&replacement); *node = replacement; return Some(selected); }
        if matches!(right.as_ref(), Node::Leaf(Leaf { id: found, .. }) if *found == id) { let replacement = std::mem::replace(&mut **left, Node::Leaf(Leaf { id: usize::MAX, buffer: String::new(), point: 0, top_line: 0, hscroll: 0, wrap_row: 0, wrap_source: 0 })); let selected = Self::first_id(&replacement); *node = replacement; return Some(selected); }
        Self::delete_leaf(left, id).or_else(|| Self::delete_leaf(right, id))
    } } }
    fn first_id(node: &Node) -> usize { match node { Node::Leaf(leaf) => leaf.id, Node::Split { left, .. } => Self::first_id(left) } }
}
