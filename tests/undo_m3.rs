mod support;

use std::str::FromStr;

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::{Key, KeyBase}};
use support::oracle;

fn key(notation: &str) -> Key { Key::from_str(notation).expect("valid key") }
fn press(editor: &mut Editor, keys: &str) { for notation in keys.split_whitespace() { editor.handle_key(key(notation)); } }
fn type_text(editor: &mut Editor, text: &str) {
    for character in text.chars() { editor.handle_key(Key::named(KeyBase::Char(character))); }
}
fn text(editor: &Editor) -> String { editor.buffer().contents() }

#[test]
fn replays_all_undo_recordings() {
    let report = oracle::replay_group("undo").expect("undo fixtures load");
    assert_eq!(report.replayed_count(), 5, "every undo recording is replayed");
    let allowed_skips: Vec<String> = vec![];
    assert_eq!(report.skipped(), allowed_skips, "new unreproducible setup must be allow-listed");
    assert!(report.divergences().is_empty(), "undo has no spec-approved divergences: {report:#?}");
    assert!(report.mismatches().is_empty(), "fixture mismatches: {report:#?}");
}

#[test]
fn undo_tree_groups_self_inserts_and_keeps_branches() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    type_text(&mut editor, "abc");
    press(&mut editor, "C-/");
    assert_eq!(text(&editor), "");
    press(&mut editor, "C-?");
    assert_eq!(text(&editor), "abc");
    assert_eq!(editor.buffer().point_char_index(), 0, "redo restores the recorded point");

    press(&mut editor, "C-/");
    type_text(&mut editor, "X");
    press(&mut editor, "M-_");
    assert_eq!(text(&editor), "X");
    assert_eq!(editor.last_command_error().as_deref(), Some("No further redo information"));
    press(&mut editor, "C-/ C-/");
    assert_eq!(editor.last_command_error().as_deref(), Some("No further undo information"));
}

#[test]
fn undo_reverts_yank_kill_selection_and_minibuffer_insert_without_changing_kill_ring() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.kill_ring_mut().kill_new("yanked");
    press(&mut editor, "C-y C-/");
    assert_eq!(text(&editor), "");
    assert_eq!(editor.kill_ring().latest(), Some("yanked"));

    let mut buffer = Buffer::new();
    buffer.insert_str("one two");
    buffer.set_point(7).unwrap();
    buffer.set_mark_at(3).unwrap();
    let mut editor = Editor::new(buffer).unwrap();
    press(&mut editor, "C-w C-/");
    assert_eq!(text(&editor), "one two");
    assert_eq!(editor.buffer().active_mark_char_index(), None);

    let mut buffer = Buffer::new();
    buffer.insert_str("one two");
    buffer.set_point(7).unwrap();
    buffer.set_mark_at(3).unwrap();
    let mut editor = Editor::new(buffer).unwrap();
    type_text(&mut editor, "X");
    press(&mut editor, "C-/");
    assert_eq!(text(&editor), "one two");
    assert_eq!(editor.buffer().active_mark_char_index(), None);

    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.eval("Editor.command(:ask) { Editor.insert(Editor.read_string('Text: ')) }\nEditor.bind('C-c a', :ask)", "undo-test.rb");
    press(&mut editor, "C-c a");
    type_text(&mut editor, "answer");
    press(&mut editor, "RET C-/");
    assert_eq!(text(&editor), "");
}
