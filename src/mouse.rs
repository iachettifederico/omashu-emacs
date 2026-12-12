//! Front-end-independent mouse events and cell hit testing.

use std::time::Duration;

use crate::keys::Modifiers;

/// A terminal-cell position.  Columns and rows are one-based, matching xterm SGR.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MousePosition { pub column: usize, pub row: usize }
impl MousePosition { pub fn cell(column: usize, row: usize) -> Self { Self { column, row } } }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseEventKind { Down, Up, Drag }

/// The semantic direction of a bindable wheel event.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WheelDirection { Up, Down }

/// One normalized wheel notch. Pixel deltas are reduced to notches by the front end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WheelEvent { pub direction: WheelDirection, pub position: MousePosition, pub modifiers: Modifiers, pub at: Duration }
impl WheelEvent { pub fn new(direction: WheelDirection, position: MousePosition, modifiers: Modifiers, at: Duration) -> Self { Self { direction, position, modifiers, at } } }

/// The bindable Emacs mouse event names produced from a button-one gesture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MouseKey { DownMouse1, Mouse1, DragMouse1, DoubleMouse1, TripleMouse1, WheelUp, WheelDown }

impl MouseKey {
    pub fn notation(self) -> &'static str { match self {
        Self::DownMouse1 => "down-mouse-1", Self::Mouse1 => "mouse-1", Self::DragMouse1 => "drag-mouse-1",
        Self::DoubleMouse1 => "double-mouse-1", Self::TripleMouse1 => "triple-mouse-1",
        Self::WheelUp => "wheel-up", Self::WheelDown => "wheel-down",
    } }
}

/// One normalized primary-button event.  The supplied timestamp makes replay deterministic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MouseEvent { pub kind: MouseEventKind, pub position: MousePosition, pub modifiers: Modifiers, pub at: Duration }
impl MouseEvent { pub fn new(kind: MouseEventKind, position: MousePosition, modifiers: Modifiers, at: Duration) -> Self { Self { kind, position, modifiers, at } } }

#[derive(Clone, Copy, Debug)]
pub(crate) struct Press { pub point: usize, pub dragged: bool }
#[derive(Default)]
pub(crate) struct Tracker { pub press: Option<Press>, pub last_click: Option<(MousePosition, Duration, u8)> }

pub(crate) fn click_count(tracker: &mut Tracker, position: MousePosition, now: Duration) -> u8 {
    let count = tracker.last_click.map(|(previous, then, count)| {
        let close = previous.column.abs_diff(position.column) <= 1 && previous.row.abs_diff(position.row) <= 1;
        if close && now.saturating_sub(then) <= Duration::from_millis(500) { count.saturating_add(1) } else { 1 }
    }).unwrap_or(1).min(3);
    tracker.last_click = Some((position, now, count));
    count
}
