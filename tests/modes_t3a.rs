use std::str::FromStr;

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::Key};

fn key(notation: &str) -> Key { Key::from_str(notation).expect("valid key") }
fn press(editor: &mut Editor, keys: &str) {
    for notation in keys.split_whitespace() { editor.handle_key(key(notation)); }
}
#[test]
fn mode_bindings_shadow_global_only_in_buffers_of_that_mode() {
    let mut dired = Buffer::new();
    assert_eq!(dired.mode_name(), "fundamental-mode");
    assert!(!dired.is_read_only());
    dired.set_mode_name("dired-mode");
    assert_eq!(dired.mode_name(), "dired-mode");
    let mut editor = Editor::new(dired).unwrap();
    editor.eval(
        "Editor.command(:global_g) { Editor.insert('global') }\nEditor.command(:dired_g) { Editor.insert('dired') }\nEditor.bind('g', :global_g)",
        "mode-test.rb",
    );
    editor.bind_in_mode("dired-mode", "g", "dired_g").unwrap();

    editor.handle_key(key("g"));
    assert_eq!(editor.buffer().contents(), "dired");

    editor.find_file("other-mode-buffer.txt").unwrap();
    editor.handle_key(key("g"));
    assert_eq!(editor.buffer().contents(), "global");

    assert!(editor.switch_to_buffer("*scratch*"));
    editor.handle_key(key("g"));
    assert_eq!(editor.buffer().contents(), "direddired");
}

#[test]
fn mode_and_global_keymap_prefixes_combine() {
    let mut buffer = Buffer::new();
    buffer.set_mode_name("dired-mode");
    let mut editor = Editor::new(buffer).unwrap();
    editor.eval(
        "Editor.command(:mode_command) { Editor.insert('mode') }\nEditor.command(:global_command) { Editor.insert('global') }\nEditor.bind('C-c y', :global_command)",
        "mode-test.rb",
    );
    editor.bind_in_mode("dired-mode", "C-c x", "mode_command").unwrap();

    press(&mut editor, "C-c x");
    assert_eq!(editor.buffer().contents(), "mode");
    press(&mut editor, "C-c y");
    assert_eq!(editor.buffer().contents(), "modeglobal");
}

#[test]
fn ruby_bind_in_mode_binds_only_the_named_mode() {
    let mut buffer = Buffer::new();
    buffer.set_mode_name("dired-mode");
    let mut editor = Editor::new(buffer).unwrap();
    editor.eval(
        "Editor.command(:refresh) { Editor.insert('refresh') }\nEditor.bind_in_mode('dired-mode', 'g', :refresh)",
        "mode-test.rb",
    );
    assert_eq!(editor.echo_message(), "");
    editor.handle_key(key("g"));
    assert_eq!(editor.buffer().contents(), "refresh");
}

#[test]
fn read_only_rejects_edits_without_changing_text_kill_ring_or_undo_history() {
    let mut buffer = Buffer::new();
    buffer.insert_str("one two");
    let mut editor = Editor::new(buffer).unwrap();
    editor.handle_key(key("!")); // Establish history that rejected edits must not replace.
    editor.set_current_buffer_read_only(true);
    editor.kill_ring_mut().kill_new("kept");

    for notation in ["x", "DEL", "C-y", "C-k"] {
        editor.handle_key(key(notation));
        assert_eq!(editor.buffer().contents(), "one two!", "{notation} must not edit");
        assert_eq!(editor.kill_ring().latest(), Some("kept"), "{notation} must not change the kill ring");
        assert_eq!(editor.echo_message(), "Buffer is read-only: #<buffer *scratch*>");
    }
    press(&mut editor, "C-SPC C-b C-w");
    assert_eq!(editor.buffer().contents(), "one two!", "C-w must not edit");
    assert_eq!(editor.kill_ring().latest(), Some("kept"), "C-w must not change the kill ring");
    assert_eq!(editor.echo_message(), "Buffer is read-only: #<buffer *scratch*>");

    editor.set_current_buffer_read_only(false);
    editor.handle_key(key("C-/"));
    assert_eq!(editor.buffer().contents(), "one two", "rejected edits add no undo entry");
}

#[test]
fn movement_still_works_in_a_read_only_buffer() {
    let mut buffer = Buffer::new();
    buffer.insert_str("abc");
    buffer.set_point(0).unwrap();
    buffer.set_read_only(true);
    let mut editor = Editor::new(buffer).unwrap();

    editor.handle_key(key("C-f"));
    assert_eq!(editor.buffer().point_char_index(), 1);
    assert_eq!(editor.echo_message(), "");
}
