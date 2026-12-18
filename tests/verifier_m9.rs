use std::str::FromStr;

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::{Key, KeyBase}};

#[test]
fn electric_openers_do_not_continue_after_a_read_only_rejection() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.set_current_buffer_read_only(true);
    editor.handle_key(Key::named(KeyBase::Char('(')));
    assert_eq!(editor.buffer().contents(), "");
    assert_eq!(editor.buffer().point_char_index(), 0);
}

#[test]
fn symmetric_quote_skips_its_existing_closer() {
    let mut buffer = Buffer::new();
    buffer.insert_str("\"\"");
    buffer.set_point(1).unwrap();
    let mut editor = Editor::new(buffer).unwrap();
    editor.handle_key(Key::named(KeyBase::Char('\"')));
    assert_eq!(editor.buffer().contents(), "\"\"");
    assert_eq!(editor.buffer().point_char_index(), 2);
}

#[test]
fn exiting_multiple_cursors_releases_its_markers_and_gui_return_exits() {
    let mut buffer = Buffer::new();
    buffer.insert_str("one one");
    buffer.set_point(0).unwrap();
    buffer.set_mark_at(3).unwrap();
    let mut editor = Editor::new(buffer).unwrap();
    let before = editor.live_marker_count();
    editor.handle_key(Key::from_str("H-.").unwrap());
    assert!(editor.live_marker_count() > before);
    editor.handle_key(Key::from_str("C-g").unwrap());
    editor.handle_key(Key::named(KeyBase::GuiReturn));
    assert_eq!(editor.live_marker_count(), before);
    assert!(editor.multiple_cursor_positions().is_empty());
}

#[test]
fn execute_extended_command_runs_once_and_keeps_fake_cursors() {
    let mut buffer = Buffer::new();
    buffer.insert_str("one one");
    buffer.set_point(0).unwrap();
    buffer.set_mark_at(3).unwrap();
    let mut editor = Editor::new(buffer).unwrap();
    editor.handle_key(Key::from_str("H-.").unwrap());
    let cursors = editor.multiple_cursor_positions();
    assert_eq!(cursors.len(), 1);

    // `execute-extended-command` appears in mc--default-cmds-to-run-once.
    editor.handle_key(Key::from_str("M-x").unwrap());
    assert!(editor.minibuffer().is_some());
    assert_eq!(editor.multiple_cursor_positions(), cursors);
    editor.handle_key(Key::from_str("C-g").unwrap());
    assert!(editor.minibuffer().is_none());
    assert_eq!(editor.multiple_cursor_positions(), cursors);
}

#[test]
fn gui_return_falls_back_to_ret_outside_multiple_cursors() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.handle_key(Key::named(KeyBase::GuiReturn));
    assert_eq!(editor.buffer().contents(), "\n");

    editor.handle_key(Key::from_str("C-x").unwrap());
    editor.handle_key(Key::from_str("C-f").unwrap());
    assert!(editor.minibuffer().is_some());
    editor.handle_key(Key::named(KeyBase::Char('.')));
    editor.handle_key(Key::named(KeyBase::Char('/')));
    editor.handle_key(Key::named(KeyBase::GuiReturn));
    assert!(editor.minibuffer().is_none());

    let directory = tempfile::tempdir().unwrap();
    let entry = directory.path().join("entry.txt");
    std::fs::write(&entry, "entry\n").unwrap();
    editor.dired(directory.path());
    editor.handle_key(Key::from_str("M-<").unwrap());
    editor.handle_key(Key::named(KeyBase::GuiReturn));
    assert_eq!(editor.buffer().file_path(), Some(entry.as_path()));
}
