mod support;

use std::time::Duration;

use omashu_emacs::{buffer::Buffer, clipboard::InMemoryClipboard, editor::Editor, keys::Modifiers, mouse::{MouseButton, MouseEvent, MouseEventKind, MousePosition}};
use support::oracle;

#[test]
fn replays_all_recorded_mouse_button_cases() {
    let report = oracle::replay_mouse_buttons().expect("mouse button fixtures load");
    assert_eq!(report.replayed_count(), 4, "every committed mouse-button recording replays");
    assert!(report.skipped().is_empty(), "no mouse-button recordings are skipped: {report:#?}");
    assert!(report.mismatches().is_empty(), "mouse-button recordings diverged:\n{}", report.mismatches().join("\n"));
}

#[test]
fn middle_click_inserts_primary_at_the_click_and_leaves_point_after_it() {
    let clipboard = InMemoryClipboard::new();
    clipboard.set_primary_text("PRIMARY");
    let mut buffer = Buffer::new();
    buffer.insert_str("abcd\n");
    let mut editor = Editor::with_clipboard(buffer, Box::new(clipboard)).unwrap();
    let click = MousePosition::cell(3, 1);
    editor.handle_mouse_with_gutter(MouseEvent::with_button(MouseButton::Middle, MouseEventKind::Down, click, Modifiers::default(), Duration::ZERO), false);
    editor.handle_mouse_with_gutter(MouseEvent::with_button(MouseButton::Middle, MouseEventKind::Up, click, Modifiers::default(), Duration::ZERO), false);
    assert_eq!(editor.buffer().contents(), "abPRIMARYcd\n");
    assert_eq!(editor.buffer().point_char_index(), 9);
}

#[test]
fn middle_click_binding_can_override_the_primary_yank() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.bind_global("<mouse-2>", "keyboard-quit").unwrap();
    let click = MousePosition::cell(1, 1);
    editor.handle_mouse_with_gutter(MouseEvent::with_button(MouseButton::Middle, MouseEventKind::Down, click, Modifiers::default(), Duration::ZERO), false);
    editor.handle_mouse_with_gutter(MouseEvent::with_button(MouseButton::Middle, MouseEventKind::Up, click, Modifiers::default(), Duration::ZERO), false);
    assert_eq!(editor.echo_message(), "Quit");
}

#[test]
fn active_mouse_region_is_published_to_primary_without_a_clipboard_round_trip() {
    let clipboard = InMemoryClipboard::new();
    let mut buffer = Buffer::new();
    buffer.insert_str("alpha\n");
    let mut editor = Editor::with_clipboard(buffer, Box::new(clipboard.clone())).unwrap();
    editor.handle_mouse_with_gutter(MouseEvent::with_button(MouseButton::Left, MouseEventKind::Down, MousePosition::cell(1, 1), Modifiers::default(), Duration::ZERO), false);
    editor.handle_mouse_with_gutter(MouseEvent::with_button(MouseButton::Left, MouseEventKind::Drag, MousePosition::cell(4, 1), Modifiers::default(), Duration::from_millis(10)), false);
    editor.handle_mouse_with_gutter(MouseEvent::with_button(MouseButton::Left, MouseEventKind::Up, MousePosition::cell(4, 1), Modifiers::default(), Duration::from_millis(20)), false);
    assert_eq!(clipboard.primary_text().as_deref(), Some("alp"));
}
