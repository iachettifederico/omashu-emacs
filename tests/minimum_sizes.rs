//! mouse-m10 L9 (user): "I made it very small and it crashed. We could limit the smallest size".

use std::time::Duration;

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::Modifiers, mouse::{MousePosition, WheelDirection, WheelEvent}, render::{minimum_window_size, RenderMetrics, MAX_FONT_SIZE, MIN_FONT_SIZE}};

fn control_wheel(editor: &mut Editor, direction: WheelDirection) {
    editor.handle_wheel(WheelEvent::new(direction, MousePosition::cell(1, 1), Modifiers { ctrl: true, ..Modifiers::default() }, Duration::ZERO));
}

#[test]
fn text_scale_stops_at_the_minimum_font_size_and_comes_back() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    let base = RenderMetrics::scaled(1.0).font_size;
    for _ in 0..50 { control_wheel(&mut editor, WheelDirection::Down); }
    let smallest = RenderMetrics::scaled(editor.text_scale_factor()).font_size;
    assert!(smallest >= MIN_FONT_SIZE, "font {smallest} below the minimum {MIN_FONT_SIZE}");
    assert!(smallest / 1.2 < MIN_FONT_SIZE, "one more step would go below the minimum, so the floor is the last step above it");
    let floor_amount = editor.text_scale_amount();
    for _ in 0..(-floor_amount) { control_wheel(&mut editor, WheelDirection::Up); }
    assert_eq!(RenderMetrics::scaled(editor.text_scale_factor()).font_size, base, "scaling back up returns to the default size");
}

#[test]
fn window_cannot_shrink_below_a_usable_minimum() {
    for factor in [1.0_f32, 1.2, 1.2_f32.powi(3)] {
        let metrics = RenderMetrics { cell_width: 10.0 * factor, ..RenderMetrics::scaled(factor) };
        let (width, height) = minimum_window_size(metrics);
        // The minimum frame fits the padding plus at least a few columns and two text lines,
        // the mode line and the minibuffer, so drawing never gets negative or empty areas.
        assert!(width >= 2.0 * metrics.padding + 10.0 * metrics.cell_width, "{width}");
        assert!(height >= 2.0 * metrics.padding + 4.0 * metrics.line_height, "{height}");
    }
}

// mouse-m10 L10 (user): "we should limit the biggest font as well because it can grow too much".
#[test]
fn text_scale_stops_at_the_maximum_font_size_and_comes_back() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    let base = RenderMetrics::scaled(1.0).font_size;
    for _ in 0..50 { control_wheel(&mut editor, WheelDirection::Up); }
    let largest = RenderMetrics::scaled(editor.text_scale_factor()).font_size;
    assert!(largest <= MAX_FONT_SIZE, "font {largest} above the maximum {MAX_FONT_SIZE}");
    assert!(largest * 1.2 > MAX_FONT_SIZE, "one more step would exceed the maximum, so the ceiling is the last step below it");
    let ceiling_amount = editor.text_scale_amount();
    for _ in 0..ceiling_amount { control_wheel(&mut editor, WheelDirection::Down); }
    assert_eq!(RenderMetrics::scaled(editor.text_scale_factor()).font_size, base, "scaling back down returns to the default size");
}
