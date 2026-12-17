//! Text layout for the undo-tree visualizer.
//!
//! Nodes are spaced four columns apart, exactly as undo-tree's recorded
//! small-tree display.  The editor owns the session and applies navigation.

use crate::undo::UndoHistory;

pub(crate) struct Diagram {
    pub(crate) text: String,
    pub(crate) points: Vec<usize>,
}

pub(crate) fn draw(history: &UndoHistory, width: usize) -> Diagram {
    let nodes = &history.nodes;
    let mut depth = vec![0; nodes.len()];
    let mut leaves = Vec::new();
    fn visit(node: usize, nodes: &[crate::undo::Node], depth: &mut [usize], leaves: &mut Vec<usize>) {
        for &child in nodes[node].children.iter().rev() {
            depth[child] = depth[node] + 1;
            visit(child, nodes, depth, leaves);
        }
        if nodes[node].children.is_empty() { leaves.push(node); }
    }
    visit(0, nodes, &mut depth, &mut leaves);
    let start = width.saturating_sub(leaves.len().saturating_sub(1) * 4) / 2;
    let mut columns = vec![0; nodes.len()];
    for (index, node) in leaves.into_iter().enumerate() { columns[node] = start + index * 4; }
    fn place(node: usize, nodes: &[crate::undo::Node], columns: &mut [usize]) -> usize {
        if nodes[node].children.is_empty() { return columns[node]; }
        let first_child = nodes[node].children[0];
        let first = place(first_child, nodes, columns);
        let last = if nodes[node].children.len() == 1 { first }
            else { place(*nodes[node].children.last().expect("non-leaf has child"), nodes, columns) };
        columns[node] = (first + last) / 2;
        columns[node]
    }
    place(0, nodes, &mut columns);

    let rows = depth.iter().copied().max().unwrap_or(0) * 3 + 1;
    let mut canvas = vec![vec![' '; width.max(1)]; rows];
    for (node, entry) in nodes.iter().enumerate() {
        let x = columns[node].min(width.saturating_sub(1));
        let y = depth[node] * 3;
        canvas[y][x] = if node == history.current { 'x' } else { 'o' };
        for &child in &entry.children {
            if y + 2 >= rows { continue; }
            canvas[y + 1][x] = '|';
            let child_x = columns[child].min(width.saturating_sub(1));
            if child_x < x && x > 0 { canvas[y + 2][x - 1] = '/'; }
            if child_x > x && x + 1 < width { canvas[y + 2][x + 1] = '\\'; }
        }
    }
    let mut text = String::new();
    let mut points = vec![0; nodes.len()];
    for (row, cells) in canvas.iter().enumerate() {
        text.push('\n');
        let mut end = cells.iter().rposition(|cell| *cell != ' ').map(|position| position + 1).unwrap_or(0);
        // undo-tree's vertical stroke reserves its following connector cell.
        if row % 3 == 1 && end > 0 { end = (end + 1).min(cells.len()); }
        for cell in &cells[..end] { text.push(*cell); }
        for (node, node_depth) in depth.iter().enumerate() {
            if *node_depth * 3 == row { points[node] = text.len() - end + columns[node].min(width.saturating_sub(1)); }
        }
    }
    Diagram { text, points }
}
