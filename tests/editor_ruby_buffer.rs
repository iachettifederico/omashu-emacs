use omashu_emacs::{buffer::Buffer, editor::Editor};

#[test]
fn ruby_buffer_proxy_exposes_position_region_line_and_local_text_operations() {
    let mut buffer = Buffer::new();
    buffer.insert_str("zero\nalpha\nomega");
    let mut editor = Editor::new(buffer).unwrap();
    editor.eval(
        r##"
Editor.command(:buffer_api_probe) do
  Editor::Buffer.goto(Editor::Buffer.point_min)
  Editor::Buffer.set_mark(Editor::Buffer.point)
  Editor::Buffer.forward_line(1)
  start = Editor::Buffer.line_beginning(Editor::Buffer.point)
  ending = Editor::Buffer.line_end(Editor::Buffer.point)
  Editor::Buffer.move_to_column(2)
  sample = Editor::Buffer.substring(start, ending)
  Editor::Buffer.goto(Editor::Buffer.point_max)
  Editor::Buffer.insert("!")
  Editor::Buffer.delete_region(Editor::Buffer.point_max - 1, Editor::Buffer.point_max)
  Editor.message("#{Editor::Buffer.buffer_size}:#{start}:#{ending}:#{Editor::Buffer.current_column}:#{sample}:#{Editor::Buffer.region_active?}:#{Editor::Buffer.mark}")
  Editor::Buffer.deactivate_mark
end
"##,
        "buffer-api-test.rb",
    );

    editor.run_command_by_name("buffer_api_probe").unwrap();
    assert_eq!(editor.buffer().contents(), "zero\nalpha\nomega");
    assert_eq!(editor.echo_message(), "16:5:10:5:alpha:true:0");
    assert_eq!(editor.buffer().active_mark_char_index(), None);
}
