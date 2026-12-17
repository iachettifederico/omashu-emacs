use std::time::Duration;

use my_emacs::{
    buffer::Buffer,
    editor::Editor,
    keys::Modifiers,
    mouse::{MousePosition, WheelDirection, WheelEvent},
    render::{bottom_area_layout, layout_frame_windows},
};

fn editor(text: &str) -> Editor {
    let mut buffer = Buffer::new();
    buffer.insert_str(text);
    Editor::new(buffer).unwrap()
}

#[test]
fn render_inputs_expand_a_long_logical_line_into_screen_rows() {
    let editor = editor("abcdefghijklmnopqrst");
    let bottom = bottom_area_layout(8, "", None);
    let frame = layout_frame_windows(20, 8, &bottom, editor.render_window_inputs(20, bottom.buffer_rows));
    let window = &frame.windows[0];
    assert_eq!(window.text_columns, 16);
    assert_eq!(&window.rows[..2], ["abcdefghijklmnop", "qrst"]);
    assert_eq!(window.line_numbers[0].as_ref().map(|number| number.text.as_str()), Some("  1 "));
    assert_eq!(window.line_numbers[1], None, "continuation rows have no number");
}

#[test]
fn mouse_and_wheel_use_wrapped_screen_rows() {
    let mut editor = editor("abcdefghijklmnopqrst\nsecond");
    editor.set_frame_size(20, 8);
    // The continuation row is frame row two after the hidden menu row.
    assert_eq!(editor.mouse_hit_test(MousePosition::cell(7, 2), true), Some(18));

    editor.handle_wheel(WheelEvent::new(WheelDirection::Down, MousePosition::cell(10, 1), Modifiers::default(), Duration::ZERO));
    assert_eq!(editor.window_scroll_offsets(20, 8)[0].1, 16, "one wheel notch advances one screen row");
}
