//! Front-end-independent mouse events and cell hit testing.

use std::time::Duration;

use crate::keys::Modifiers;

/// A terminal-cell position.  Columns and rows are one-based, matching xterm SGR.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MousePosition { pub column: usize, pub row: usize }
impl MousePosition {
    pub fn cell(column: usize, row: usize) -> Self { Self { column, row } }
    /// Converts xterm SGR's one-based terminal cells at the replay boundary.
    /// The drawing grid uses the same body-row convention after M10 T6.
    pub fn terminal_cell(column: usize, row: usize) -> Self { Self::cell(column, row) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseEventKind { Down, Up, Drag }

/// A physical mouse button normalized by the front end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseButton { Left, Middle, Right }

/// The semantic direction of a bindable wheel event.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WheelDirection { Up, Down }

/// One normalized wheel notch. Pixel deltas are reduced to notches by the front end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WheelEvent { pub direction: WheelDirection, pub position: MousePosition, pub modifiers: Modifiers, pub at: Duration }
impl WheelEvent { pub fn new(direction: WheelDirection, position: MousePosition, modifiers: Modifiers, at: Duration) -> Self { Self { direction, position, modifiers, at } } }

/// The bindable Emacs mouse event names produced from a button-one gesture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MouseKey {
    DownMouse1, Mouse1, DragMouse1, DoubleMouse1, TripleMouse1,
    DownMouse2, Mouse2, DragMouse2,
    DownMouse3, Mouse3, DragMouse3,
    WheelUp, WheelDown,
}

impl MouseKey {
    pub fn notation(self) -> &'static str { match self {
        Self::DownMouse1 => "down-mouse-1", Self::Mouse1 => "mouse-1", Self::DragMouse1 => "drag-mouse-1",
        Self::DoubleMouse1 => "double-mouse-1", Self::TripleMouse1 => "triple-mouse-1",
        Self::DownMouse2 => "down-mouse-2", Self::Mouse2 => "mouse-2", Self::DragMouse2 => "drag-mouse-2",
        Self::DownMouse3 => "down-mouse-3", Self::Mouse3 => "mouse-3", Self::DragMouse3 => "drag-mouse-3",
        Self::WheelUp => "wheel-up", Self::WheelDown => "wheel-down",
    } }
}

/// One normalized mouse-button event. The supplied timestamp makes replay deterministic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MouseEvent { pub button: MouseButton, pub kind: MouseEventKind, pub position: MousePosition, pub modifiers: Modifiers, pub at: Duration }
impl MouseEvent {
    /// Creates a primary-button event, retaining the M10 T2 public API.
    pub fn new(kind: MouseEventKind, position: MousePosition, modifiers: Modifiers, at: Duration) -> Self {
        Self { button: MouseButton::Left, kind, position, modifiers, at }
    }

    /// Creates an event for an explicit physical button.
    pub fn with_button(button: MouseButton, kind: MouseEventKind, position: MousePosition, modifiers: Modifiers, at: Duration) -> Self {
        Self { button, kind, position, modifiers, at }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Press { pub button: MouseButton, pub point: usize, pub cell: MousePosition, pub at: Duration, pub dragged: bool, pub resize: Option<crate::windows::Axis> }
#[derive(Default)]
pub(crate) struct Tracker {
    pub press: Option<Press>,
    pub last_click: Option<(MousePosition, Duration, u8)>,
    pub last_right_click: Option<MousePosition>,
}

pub(crate) fn click_count(tracker: &mut Tracker, position: MousePosition, now: Duration) -> u8 {
    let count = tracker.last_click.map(|(previous, then, count)| {
        let close = previous.column.abs_diff(position.column) <= 1 && previous.row.abs_diff(position.row) <= 1;
        if close && now.saturating_sub(then) <= Duration::from_millis(500) { count.saturating_add(1) } else { 1 }
    }).unwrap_or(1).min(3);
    tracker.last_click = Some((position, now, count));
    count
}
