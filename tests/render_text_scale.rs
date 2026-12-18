use std::time::Duration;

use glyphon::FontSystem;
use omashu_emacs::{
    buffer::Buffer,
    editor::Editor,
    keys::Modifiers,
    mouse::{MousePosition, WheelDirection, WheelEvent},
    render::{cell_rect_with_metrics, frame_cell_counts, glyph_x_with_icon_prefix_with_metrics, pixel_to_cell_with_metrics, RenderMetrics, TEXT_SCALE_STEP},
};

fn scale_up(editor: &mut Editor, times: usize) {
    for _ in 0..times {
        editor.handle_wheel(WheelEvent::new(WheelDirection::Up, MousePosition::cell(1, 1), Modifiers { ctrl: true, ..Modifiers::default() }, Duration::ZERO));
    }
}

#[test]
fn control_wheel_scales_the_whole_frame_from_one_metrics_source() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    let mut fonts = FontSystem::new();
    let original = RenderMetrics::new(&mut fonts, editor.text_scale_factor());
    let (width, height) = (900.0, 650.0);

    scale_up(&mut editor, 1);
    let once = RenderMetrics::new(&mut fonts, editor.text_scale_factor());
    assert!((once.factor - TEXT_SCALE_STEP).abs() < f32::EPSILON);
    assert!((once.font_size - original.font_size * TEXT_SCALE_STEP).abs() < 0.01);
    assert!((once.line_height - original.line_height * TEXT_SCALE_STEP).abs() < 0.01);
    assert!((once.cell_width - original.cell_width * TEXT_SCALE_STEP).abs() < 0.5);

    scale_up(&mut editor, 1);
    let twice = RenderMetrics::new(&mut fonts, editor.text_scale_factor());
    let factor = TEXT_SCALE_STEP.powi(2);
    assert!((twice.factor - factor).abs() < f32::EPSILON);
    assert!((twice.font_size - original.font_size * factor).abs() < 0.01);
    assert!((twice.line_height - original.line_height * factor).abs() < 0.01);
    assert!((twice.cell_width - original.cell_width * factor).abs() < 0.5);

    let (original_columns, original_rows) = frame_cell_counts(width, height, original);
    let (scaled_columns, scaled_rows) = frame_cell_counts(width, height, twice);
    assert!(scaled_columns < original_columns && scaled_rows < original_rows, "larger text must shrink the fixed-pixel frame grid");

    // Corrected by M10 verify finding 1: the drawn first body row hits the first buffer line.
    let cell = MousePosition::cell(3, 1);
    let center_x = twice.padding + 2.5 * twice.cell_width;
    let center_y = twice.padding + 1.5 * twice.line_height;
    assert_eq!(pixel_to_cell_with_metrics(center_x.into(), center_y.into(), twice), cell);

    let (_, top, right, bottom) = cell_rect_with_metrics(1..2, 2..3, twice);
    assert!((right - (twice.padding + 3.0 * twice.cell_width)).abs() < 0.001);
    assert!((bottom - (twice.padding + 2.0 * twice.line_height)).abs() < 0.001);
    assert!((right - (twice.padding + 2.0 * twice.cell_width) - twice.cell_width).abs() < 0.001);
    assert!((bottom - top - twice.line_height).abs() < 0.001);

    if let Some(icon_size) = twice.nerd_icon_font_size(&mut fonts, '\u{f15c}') {
        let glyph_x = glyph_x_with_icon_prefix_with_metrics(&mut fonts, '\u{f15c}', "alpha", icon_size, 0, twice);
        assert!((glyph_x - 2.0 * twice.cell_width).abs() < 0.5, "icon plus space remains two grid cells");
    }

    for _ in 0..2 {
        editor.handle_wheel(WheelEvent::new(WheelDirection::Down, MousePosition::cell(1, 1), Modifiers { ctrl: true, ..Modifiers::default() }, Duration::ZERO));
    }
    let restored = RenderMetrics::new(&mut fonts, editor.text_scale_factor());
    assert_eq!(editor.text_scale_amount(), 0);
    assert_eq!(restored, original, "C-wheel-down restores the original metrics exactly");
}
