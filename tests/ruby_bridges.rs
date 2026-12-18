use std::str::FromStr;

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::Key};

fn press(editor: &mut Editor, keys: &str) {
    for key in keys.split_whitespace() {
        editor.handle_key(Key::from_str(key).expect("test key notation"));
    }
}

#[test]
fn ruby_run_command_dispatches_builtin_and_ruby_commands() {
    let mut buffer = Buffer::new();
    buffer.insert_str("if ready\nputs :ok\nend\n");
    buffer.set_mark_at(0).expect("mark");
    buffer.set_point(buffer.size()).expect("point");
    let mut editor = Editor::new(buffer).expect("editor");
    editor.set_current_mode_name("ruby-mode");
    editor.eval(
        r##"
Editor.command(:bridge_indent) { Editor.run_command("indent-region") }
Editor.command(:bridge_ruby) { Editor.run_command("bridge_target") }
Editor.command(:bridge_target) { Editor.insert("# bridge") }
"##,
        "ruby-bridges.rb",
    );

    editor.run_command_by_name("bridge_indent").expect("built-in bridge dispatches");
    assert_eq!(editor.buffer().contents(), "if ready\n  puts :ok\nend\n");
    editor.run_command_by_name("bridge_ruby").expect("Ruby bridge dispatches");
    assert_eq!(editor.buffer().contents(), "if ready\n  puts :ok\nend\n# bridge");
}

#[test]
fn ruby_run_command_resumes_after_a_minibuffer_command_finishes() {
    let mut editor = Editor::new(Buffer::new()).expect("editor");
    editor.eval(
        r#"Editor.command(:bridge_find_file) do
  Editor.run_command("find-file")
  Editor.message("find completed")
end"#,
        "ruby-bridges.rb",
    );

    editor.run_command_by_name("bridge_find_file").expect("starts find-file");
    assert!(editor.minibuffer().is_some(), "the dispatched command owns its minibuffer read");
    press(&mut editor, "C-g");
    assert_eq!(editor.echo_message(), "find completed");
}

#[test]
fn ruby_run_command_reports_unknown_names_as_user_errors() {
    let mut editor = Editor::new(Buffer::new()).expect("editor");
    editor.eval(
        r#"Editor.command(:unknown_bridge) do
  begin
    Editor.run_command("not-a-command")
  rescue Editor::UserError => error
    Editor.message(error.message)
  end
end"#,
        "ruby-bridges.rb",
    );

    editor.run_command_by_name("unknown_bridge").expect("Ruby handles user error");
    assert_eq!(editor.echo_message(), "No such command: not-a-command");
}

#[test]
fn ruby_reads_key_sequences_and_leaves_normal_dispatch_intact() {
    let mut editor = Editor::new(Buffer::new()).expect("editor");
    editor.eval(
        r#"Editor.command(:read_keys) { Editor.message(Editor.read_key_sequence("Keys: ")) }"#,
        "ruby-bridges.rb",
    );

    editor.run_command_by_name("read_keys").expect("starts key read");
    assert_eq!(editor.echo_message(), "Keys: ");
    press(&mut editor, "C-c x");
    assert_eq!(editor.echo_message(), "C-c x");

    editor.run_command_by_name("read_keys").expect("starts another key read");
    press(&mut editor, "H-k");
    assert_eq!(editor.echo_message(), "H-k");

    press(&mut editor, "C-x C-f");
    assert!(editor.minibuffer().is_some(), "normal C-x prefix dispatches after a completed read");
}

#[test]
fn ruby_key_sequence_read_quits_and_can_nest_a_command_bridge() {
    let mut editor = Editor::new(Buffer::new()).expect("editor");
    editor.eval(
        r#"
Editor.command(:read_or_quit) { Editor.read_key_sequence("Keys: ") }
Editor.command(:nested_target) { Editor.insert("nested") }
Editor.command(:nested_bridge) do
  Editor.read_key_sequence("Keys: ")
  Editor.run_command("nested_target")
end
"#,
        "ruby-bridges.rb",
    );

    editor.run_command_by_name("read_or_quit").expect("starts key read");
    press(&mut editor, "C-g");
    assert_eq!(editor.echo_message(), "Quit");

    editor.run_command_by_name("nested_bridge").expect("starts nested key read");
    press(&mut editor, "C-c x");
    assert_eq!(editor.buffer().contents(), "nested");
}
