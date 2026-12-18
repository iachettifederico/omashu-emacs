mod support;

use std::time::Duration;

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::Modifiers, mouse::{MouseEvent, MouseEventKind, MousePosition}, render::pixel_to_cell};
use support::oracle;

#[test]
fn replays_all_recorded_mouse_cases() {
    let report = oracle::replay_mouse().expect("mouse fixtures load");
    assert_eq!(report.replayed_count(), 10, "every committed mouse recording replays");
    assert!(report.skipped().is_empty(), "no mouse recordings are skipped: {report:#?}");
    assert!(report.mismatches().is_empty(), "mouse recordings diverged:\n{}", report.mismatches().join("\n"));
}

#[test]
fn hyper_click_adds_then_removes_a_fake_cursor_and_menu_chord_translates_to_hyper() {
    let mut buffer = Buffer::new();
    buffer.insert_str("alpha\nbeta\n");
    let mut editor = Editor::new(buffer).unwrap();
    let click = MousePosition::cell(8, 2);
    editor.handle_mouse(MouseEvent::new(MouseEventKind::Down, click, Modifiers { hyper: true, ..Modifiers::default() }, Duration::ZERO));
    editor.handle_mouse(MouseEvent::new(MouseEventKind::Up, click, Modifiers { hyper: true, ..Modifiers::default() }, Duration::ZERO));
    assert_eq!(editor.multiple_cursor_positions(), vec![(9, None, false)]);
    editor.handle_mouse(MouseEvent::new(MouseEventKind::Down, click, Modifiers { ctrl: true, meta: true, super_key: true, ..Modifiers::default() }, Duration::from_millis(10)));
    editor.handle_mouse(MouseEvent::new(MouseEventKind::Up, click, Modifiers { ctrl: true, meta: true, super_key: true, ..Modifiers::default() }, Duration::from_millis(10)));
    assert!(editor.multiple_cursor_positions().is_empty());
}

#[test]
fn renderer_pixels_use_its_cell_metrics_and_padded_origin() {
    // Corrected by M10 verify finding 1: the drawn first body row hits the first buffer line.
    assert_eq!(pixel_to_cell(12.0, 12.0, 8.0), MousePosition::cell(1, 1));
    assert_eq!(pixel_to_cell(35.9, 59.9, 8.0), MousePosition::cell(3, 1));
    assert_eq!(pixel_to_cell(0.0, 0.0, 8.0), MousePosition::cell(1, 1));
}

#[test]
fn hit_testing_uses_cells_and_clamps_gutter_past_eol_and_below_window() {
    let mut buffer = Buffer::new();
    buffer.insert_str("alpha\nb\ngamma\n");
    let editor = Editor::new(buffer).unwrap();
    // Corrected by M10 verify finding 1: the drawn first body row hits the first buffer line.
    assert_eq!(editor.mouse_hit_test(MousePosition::cell(1, 1), true), Some(0));
    assert_eq!(editor.mouse_hit_test(MousePosition::cell(30, 2), false), Some(7));
    assert_eq!(editor.mouse_hit_test(MousePosition::cell(4, 24), false), Some(14));
}
