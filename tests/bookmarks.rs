use std::{fs, path::{Path, PathBuf}};

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::Key};
use serde_json::Value;

fn recordings() -> Value { serde_json::from_str(include_str!("../fixtures/bookmarks.json")).unwrap() }
fn press(editor: &mut Editor, keys: &str) { for key in keys.split_whitespace() { editor.handle_key(key.parse::<Key>().unwrap()); } }
fn type_text(editor: &mut Editor, text: &str) { for character in text.chars() { editor.handle_key(Key::named(omashu_emacs::keys::KeyBase::Char(character))); } }
fn file(root: &Path, name: &str) -> PathBuf {
    let path = root.join(name);
    fs::write(&path, "alpha\nbeta\ngamma\n").unwrap();
    path
}

#[test]
fn replays_set_jump_overwrite_and_persistence_recordings() {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let fixture = recordings();
    let path = file(root.path(), "bookmark-record.txt");
    let mut editor = Editor::new(Buffer::open(&path).unwrap()).unwrap();
    editor.set_data_directory(data.path().to_path_buf());

    editor.goto_char(fixture["set"]["point"].as_u64().unwrap() as usize).unwrap();
    press(&mut editor, "H-)");
    assert_eq!(editor.minibuffer().unwrap().display_prompt, fixture["set"]["prompt"].as_str().unwrap());
    type_text(&mut editor, "named"); press(&mut editor, "RET");
    assert!(data.path().join("bookmarks").is_file());

    editor.goto_char(0).unwrap();
    press(&mut editor, "H-0");
    let jump = editor.minibuffer().unwrap_or_else(|| panic!("jump prompt missing: {}", editor.echo_message()));
    assert!(jump.display_prompt.ends_with(fixture["jump"]["prompt"].as_str().unwrap()));
    assert_eq!(jump.candidates.iter().map(|candidate| candidate.text.as_str()).collect::<Vec<_>>(), fixture["jump"]["candidates"].as_array().unwrap().iter().map(Value::as_str).collect::<Option<Vec<_>>>().unwrap());
    type_text(&mut editor, "named"); press(&mut editor, "RET");
    assert_eq!(editor.buffer().file_path(), Some(path.as_path()));
    assert_eq!(editor.buffer().point_char_index(), fixture["jump"]["point"].as_u64().unwrap() as usize);

    editor.goto_char(fixture["overwrite"]["point"].as_u64().unwrap() as usize).unwrap();
    press(&mut editor, "H-)"); type_text(&mut editor, "named"); press(&mut editor, "RET");
    assert_eq!(fs::read_to_string(data.path().join("bookmarks")).unwrap().lines().count(), fixture["overwrite"]["count"].as_u64().unwrap() as usize);

    let mut restarted = Editor::new(Buffer::new()).unwrap();
    restarted.set_data_directory(data.path().to_path_buf());
    press(&mut restarted, "H-0"); type_text(&mut restarted, "named"); press(&mut restarted, "RET");
    assert_eq!(restarted.buffer().file_path(), Some(path.as_path()));
    assert_eq!(restarted.buffer().point_char_index(), fixture["overwrite"]["point"].as_u64().unwrap() as usize);
}

#[test]
fn bookmarks_do_not_write_without_data_and_data_names_are_fixed_leaves() {
    let root = tempfile::tempdir().unwrap();
    let path = file(root.path(), "note.txt");
    let mut editor = Editor::new(Buffer::open(&path).unwrap()).unwrap();
    press(&mut editor, "H-)"); type_text(&mut editor, "named"); press(&mut editor, "RET");
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1, "library editor must not write persistent bookmark data");

    let error = editor.eval_result("Editor.data_write('../bookmarks', 'contents')", "test.rb").unwrap_err();
    assert!(error.contains("Editor::UserError") && error.contains("fixed leaf name"));
    let error = editor.eval_result("Editor.data_write('', 'contents')", "test.rb").unwrap_err();
    assert!(error.contains("Editor::UserError") && error.contains("fixed leaf name"));
}
