use std::time::Duration;

use omashu_emacs::{
    buffer::Buffer,
    editor::Editor,
    keys::Modifiers,
    mouse::{MouseEvent, MouseEventKind, MousePosition, WheelDirection, WheelEvent},
    render::{cell_rect, physical_to_logical_pixels, pixel_to_cell},
    windows::{Axis, Windows},
};

fn buffer_with_lines(count: usize) -> Buffer {
    let mut buffer = Buffer::new();
    for _ in 0..count { buffer.insert_str("aa\n"); }
    buffer
}

#[test]
fn drawn_split_body_rows_hit_their_source_lines_with_or_without_a_gutter() {
    let mut editor = Editor::new(buffer_with_lines(30)).unwrap();
    editor.set_frame_size(80, 24);
    // Point starts at the top: inserting the lines left it at EOF, and (like Emacs redisplay) the window
    // scrolls to keep point visible (M13 T2), which would move these rows away from the buffer origin.
    editor.goto_char(0).unwrap();
    editor.run_command_by_name("split-window-right").unwrap();
    let window = editor.window_layout(80, 24)[0].clone();
    let body_rows = window.edges[3] - window.edges[1] - 1;
    for (drawn_row, source_line) in [(window.edges[1], 0), (window.edges[1] + body_rows - 1, body_rows - 1)] {
        let (_, top, _, bottom) = cell_rect(drawn_row..drawn_row + 1, 0..1, 10.0);
        let position = pixel_to_cell(17.0, ((top + bottom) / 2.0).into(), 10.0);
        assert_eq!(editor.mouse_hit_test(position, false), Some(source_line * 3));
        assert_eq!(editor.mouse_hit_test(position, true), Some(source_line * 3));
    }
}

#[test]
fn physical_cursor_positions_are_converted_to_logical_pixels_before_hit_testing() {
    assert_eq!(physical_to_logical_pixels(80.0, 48.0, 2.0), (40.0, 24.0));
}

#[test]
fn nested_resize_reserves_each_subtree_minimum_and_small_frames_refuse_resize() {
    let mut windows = Windows::new("main", 0);
    windows.split_selected(Axis::Vertical, 80, 30).unwrap();
    windows.split_selected(Axis::Vertical, 80, 30).unwrap();
    assert!(windows.resize_boundary(Axis::Vertical, 40, 0, 80, 30));
    assert!(windows.snapshots(80, 30).iter().all(|window| window.edges[2] - window.edges[0] >= Windows::MIN_WIDTH));

    let mut tiny = Windows::new("main", 0);
    tiny.split_selected(Axis::Vertical, 80, 30).unwrap();
    let before = tiny.snapshots(15, 30);
    assert!(!tiny.resize_boundary(Axis::Vertical, 8, 1, 15, 30));
    assert_eq!(tiny.snapshots(15, 30), before);
}

#[test]
fn resize_drag_tracks_the_boundary_after_each_motion() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.set_frame_size(80, 24);
    editor.run_command_by_name("split-window-right").unwrap();
    let event = |kind, column, at| MouseEvent::new(kind, MousePosition::cell(column, 2), Modifiers::default(), Duration::from_millis(at));
    editor.handle_mouse(event(MouseEventKind::Down, 40, 0));
    editor.handle_mouse(event(MouseEventKind::Drag, 50, 10));
    editor.handle_mouse(event(MouseEventKind::Drag, 60, 20));
    editor.handle_mouse(event(MouseEventKind::Up, 60, 30));
    assert_eq!(editor.window_layout(80, 24)[0].edges[2], 60);
}

#[test]
fn hscroll_changes_rendered_columns_and_clicks_map_back_to_buffer_columns() {
    let mut buffer = Buffer::new();
    buffer.insert_str("0123456789\n");
    let mut editor = Editor::new(buffer).unwrap();
    let position = MousePosition::cell(5, 1);
    editor.handle_wheel(WheelEvent::new(WheelDirection::Down, position, Modifiers { shift: true, ..Modifiers::default() }, Duration::ZERO));
    editor.handle_wheel(WheelEvent::new(WheelDirection::Down, position, Modifiers { shift: true, ..Modifiers::default() }, Duration::from_millis(1)));
    assert_eq!(editor.render_window_inputs(80, 24)[0].lines[0], "23456789");
    assert_eq!(editor.mouse_hit_test(MousePosition::cell(1, 1), false), Some(2));
}

#[test]
fn same_cell_motion_remains_a_click_but_cross_cell_motion_drags() {
    let mut same_cell = Editor::new(buffer_with_lines(2)).unwrap();
    let first = MousePosition::cell(1, 1);
    same_cell.handle_mouse(MouseEvent::new(MouseEventKind::Down, first, Modifiers::default(), Duration::ZERO));
    same_cell.handle_mouse(MouseEvent::new(MouseEventKind::Drag, first, Modifiers::default(), Duration::from_millis(10)));
    same_cell.handle_mouse(MouseEvent::new(MouseEventKind::Up, first, Modifiers::default(), Duration::from_millis(20)));
    assert!(!same_cell.buffer().region_active());

    let mut moved = Editor::new(buffer_with_lines(2)).unwrap();
    moved.handle_mouse(MouseEvent::new(MouseEventKind::Down, first, Modifiers::default(), Duration::ZERO));
    moved.handle_mouse(MouseEvent::new(MouseEventKind::Drag, MousePosition::cell(3, 1), Modifiers::default(), Duration::from_millis(10)));
    moved.handle_mouse(MouseEvent::new(MouseEventKind::Up, MousePosition::cell(3, 1), Modifiers::default(), Duration::from_millis(20)));
    assert!(moved.buffer().region_active());
}
