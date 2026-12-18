mod support;

use std::time::Duration;

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::Modifiers, mouse::{MousePosition, WheelDirection, WheelEvent}, render::{pixel_to_cell_scaled, scaled_cell_width}};
use support::oracle;

#[test]
fn replays_all_recorded_wheel_cases() {
    let report = oracle::replay_mouse_wheel().expect("wheel fixtures load");
    assert_eq!(report.replayed_count(), 6);
    assert!(report.mismatches().is_empty(), "wheel recordings diverged:\n{}", report.mismatches().join("\n"));
}

#[test]
fn wheel_targets_the_window_under_the_pointer_without_selecting_it() {
    let mut buffer = Buffer::new();
    buffer.insert_str("left\nleft\nleft\nleft\nleft\nleft\nleft\nleft\nleft\nleft\nleft\nleft\nleft\nleft\nleft\nleft\nleft\nleft\nleft\nleft\nleft\nleft\nleft\nleft\n");
    let mut editor = Editor::new(buffer).unwrap();
    // Point at the top: inserting left it at EOF, and the window scrolls to keep point visible (M13 T2).
    editor.goto_char(0).unwrap();
    editor.run_command_by_name("split-window-right").unwrap();
    editor.run_command_by_name("other-window").unwrap();
    editor.select_or_create_buffer("right");
    editor.insert_current_text("right\nright\nright\nright\nright\nright\nright\nright\nright\nright\nright\nright\nright\nright\nright\nright\nright\nright\nright\nright\nright\nright\nright\nright\n");
    editor.run_command_by_name("other-window").unwrap();
    editor.handle_wheel(WheelEvent::new(WheelDirection::Down, MousePosition::cell(60, 12), Modifiers::default(), Duration::ZERO));
    let windows = editor.window_layout(80, 24);
    assert!(windows[0].selected);
    assert_eq!(windows[0].top_line, 0);
    assert_eq!(windows[1].top_line, 1);
}

#[test]
fn shift_wheel_hscrolls_and_control_wheel_changes_frame_scale_in_1_2_steps() {
    let mut buffer = Buffer::new();
    buffer.insert_str("01234567890123456789012345678901234567890123456789012345678901234567890123456789\n");
    let mut editor = Editor::new(buffer).unwrap();
    let position = MousePosition::cell(40, 1);
    editor.handle_wheel(WheelEvent::new(WheelDirection::Down, position, Modifiers { shift: true, ..Modifiers::default() }, Duration::ZERO));
    assert_eq!(editor.window_layout(80, 24)[0].hscroll, 1);
    editor.handle_wheel(WheelEvent::new(WheelDirection::Up, position, Modifiers { shift: true, ..Modifiers::default() }, Duration::ZERO));
    assert_eq!(editor.window_layout(80, 24)[0].hscroll, 0);
    editor.handle_wheel(WheelEvent::new(WheelDirection::Up, position, Modifiers { ctrl: true, ..Modifiers::default() }, Duration::ZERO));
    assert_eq!(editor.text_scale_amount(), 1);
    assert!((editor.text_scale_factor() - 1.2).abs() < f32::EPSILON);
    editor.handle_wheel(WheelEvent::new(WheelDirection::Down, position, Modifiers { ctrl: true, ..Modifiers::default() }, Duration::ZERO));
    assert_eq!(editor.text_scale_amount(), 0);
}

#[test]
fn wheel_key_binding_can_override_the_default_scroll_command() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.bind_global("<wheel-down>", "text-scale-increase").unwrap();
    editor.handle_wheel(WheelEvent::new(WheelDirection::Down, MousePosition::cell(1, 1), Modifiers::default(), Duration::ZERO));
    assert_eq!(editor.text_scale_amount(), 1);
}

#[test]
fn scaled_metrics_and_hit_testing_follow_the_frame_text_scale() {
    let scale = 1.2_f32.powi(1);
    assert!((scaled_cell_width(10.0, scale) - 12.0).abs() < f32::EPSILON);
    // Corrected by M10 verify finding 1: the drawn first body row hits the first buffer line.
    assert_eq!(pixel_to_cell_scaled(35.9, 59.9, 10.0, scale), MousePosition::cell(2, 1));
}
