//! Multiple-cursor state.
//!
//! Fake cursors own Buffer marker ids, rather than copied character positions.
//! Buffer adjusts those markers as it edits its Rope, matching Emacs overlays.

use crate::killring::KillRing;

#[derive(Debug)]
pub struct Cursor {
    pub point_marker: usize,
    pub mark_marker: Option<usize>,
    pub active: bool,
    pub kill_ring: KillRing,
}

impl Cursor {
    pub fn new(point_marker: usize, mark_marker: Option<usize>, active: bool) -> Self {
        Self { point_marker, mark_marker, active, kill_ring: KillRing::new() }
    }
}
