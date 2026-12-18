use std::fs;

use omashu_emacs::{
    buffer::Buffer,
    editor::Editor,
    render::{bottom_area_layout, indent_bar_layouts, layout_frame_windows, FaceRun},
};

fn code_editor(extension: &str, text: &str, point: usize) -> Editor {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(format!("sample.{extension}"));
    fs::write(&path, text).unwrap();
    let mut buffer = Buffer::open(&path).unwrap();
    buffer.set_point(point).unwrap();
    // Keep the temporary file alive only long enough to build the parsed buffer.
    Editor::new(buffer).unwrap()
}

fn bars(editor: &Editor, columns: usize, rows: usize) -> Vec<(usize, usize, bool)> {
    let bottom = bottom_area_layout(rows, "", None);
    let frame = layout_frame_windows(columns, rows, &bottom, editor.render_window_inputs(columns, bottom.buffer_rows));
    indent_bar_layouts(&frame.windows[0]).iter().map(|bar| (bar.row, bar.column, bar.current)).collect()
}

#[test]
fn ruby_guides_cover_nested_blocks_blank_lines_and_wrapped_rows() {
    let text = "class A\n  def one\n\n    puts 'this is a deliberately long line which wraps'\n  end\nend\n";
    let editor = code_editor("rb", text, text.find("puts").unwrap());
    let actual = bars(&editor, 16, 9);
    assert!(actual.contains(&(2, 6, false)), "blank row keeps the outer guide: {actual:?}");
    assert!(actual.contains(&(3, 6, false)) && actual.contains(&(3, 8, true)), "nested row has both guides and highlights its innermost level: {actual:?}");
    assert!(actual.iter().filter(|(row, column, _)| *row > 3 && *column == 6).count() >= 1, "wrapped continuation retains the outer guide: {actual:?}");
    assert!(actual.iter().filter(|(_, _, current)| *current).count() >= 2, "the highlighted inner guide spans wrapped continuation rows: {actual:?}");
}

#[test]
fn javascript_guides_follow_blocks_and_hscroll_without_entering_the_gutter() {
    let text = "function f() {\n  if (ok) {\n    very_long_call_with_many_arguments(one, two, three);\n  }\n}\n";
    let mut editor = code_editor("js", text, text.find("very_long").unwrap());
    editor.set_frame_size(20, 8);
    // Shift-wheel is the editor's horizontal scroll gesture.
    editor.handle_wheel(omashu_emacs::mouse::WheelEvent::new(omashu_emacs::mouse::WheelDirection::Down, omashu_emacs::mouse::MousePosition::cell(8, 1), omashu_emacs::keys::Modifiers { shift: true, ..Default::default() }, std::time::Duration::ZERO));
    let actual = bars(&editor, 20, 8);
    assert!(actual.iter().any(|(_, _, current)| *current), "point's innermost JS guide is highlighted: {actual:?}");
    let bottom = bottom_area_layout(8, "", None);
    let frame = layout_frame_windows(20, 8, &bottom, editor.render_window_inputs(20, bottom.buffer_rows));
    let window = &frame.windows[0];
    let guides = indent_bar_layouts(window);
    assert!(guides.iter().all(|bar| bar.column >= window.gutter_columns && bar.column < window.gutter_columns + window.text_columns), "hscroll clips guides at the text gutter: {guides:?}");
}

#[test]
fn plain_text_and_unannotated_layout_inputs_have_no_guides() {
    let mut buffer = Buffer::new();
    buffer.insert_str("  ordinary text\n    remains plain\n");
    let editor = Editor::new(buffer).unwrap();
    assert!(bars(&editor, 20, 8).is_empty());

    let bottom = bottom_area_layout(6, "", None);
    let frame = layout_frame_windows(20, 6, &bottom, vec![omashu_emacs::render::WindowRenderInput {
        id: 1, edges: [0, 0, 20, 5], buffer_name: "plain".into(), first_line: 0, line_count: 1,
        lines: vec!["  text".into()], dired_decorations: vec![], face_runs: vec![FaceRun { line: usize::MAX, start: 0, end: 0, face: "__word_wrap_start".into() }],
        point: (0, 0), region: None, selected: true, modified: false,
    }]);
    assert!(indent_bar_layouts(&frame.windows[0]).is_empty());
}
