use std::{fs, str::FromStr};

use omashu_emacs::{buffer::Buffer, buffers::BufferList, editor::Editor, keys::{Key, KeyBase}, undo_persist};
use serde_json::Value;
use tempfile::tempdir;

fn record_edit(buffer: &mut Buffer) {
    buffer.begin_undo_group();
    buffer.set_point(buffer.size()).unwrap();
    buffer.insert_str(" after");
    buffer.finish_undo_group(false);
}

fn fixture() -> Value { serde_json::from_str(include_str!("../fixtures/undo-persistence.json")).unwrap() }

#[test]
fn buffer_list_persists_undo_and_restores_it_only_for_matching_file_contents() {
    let root = tempdir().unwrap();
    let undo = root.path().join("undo");
    let file = root.path().join("nested/note.txt");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, "before").unwrap();

    let mut buffers = BufferList::new(Buffer::new());
    buffers.set_undo_directory(Some(undo.clone()));
    let buffer = buffers.find_file(&file).unwrap();
    record_edit(buffer);
    buffer.save().unwrap();

    let mut reopened = BufferList::new(Buffer::new());
    reopened.set_undo_directory(Some(undo));
    let buffer = reopened.find_file(&file).unwrap();
    buffer.undo().unwrap();
    assert_eq!(buffer.contents(), "before");

    fs::write(&file, "changed on disk").unwrap();
    let mut changed = BufferList::new(Buffer::new());
    changed.set_undo_directory(Some(root.path().join("undo")));
    let buffer = changed.find_file(&file).unwrap();
    assert_eq!(buffer.contents(), "changed on disk");
    assert_eq!(buffer.undo().unwrap_err(), "No further undo information");
}

#[test]
fn corrupt_history_is_ignored_and_no_directory_writes_nothing() {
    let root = tempdir().unwrap();
    let file = root.path().join("note.txt");
    fs::write(&file, "before").unwrap();
    let undo = root.path().join("undo");
    fs::create_dir_all(&undo).unwrap();
    fs::write(undo.join(undo_persist::history_file_name(&file)), "not our history").unwrap();

    let mut buffers = BufferList::new(Buffer::new());
    buffers.set_undo_directory(Some(undo));
    assert_eq!(buffers.find_file(&file).unwrap().contents(), "before");

    let no_history_file = root.path().join("no-history.txt");
    fs::write(&no_history_file, "before").unwrap();
    let mut without_directory = BufferList::new(Buffer::new());
    let buffer = without_directory.find_file(&no_history_file).unwrap();
    record_edit(buffer);
    buffer.save().unwrap();
    assert!(!root.path().join("undo").join(undo_persist::history_file_name(&no_history_file)).exists());
}

#[test]
fn history_file_name_matches_the_emacs_recording() {
    let recorded = fixture();
    assert!(recorded["restores_undo"].as_bool().unwrap());
    assert!(recorded["ignored_after_disk_change"].as_bool().unwrap());
    assert_eq!(undo_persist::history_file_name(std::path::Path::new(recorded["path"].as_str().unwrap())), recorded["history_file_name"].as_str().unwrap());
}

fn key(notation: &str) -> Key { Key::from_str(notation).unwrap() }
fn type_text(editor: &mut Editor, text: &str) { for character in text.chars() { editor.handle_key(Key::named(KeyBase::Char(character))); } }

#[test]
fn editor_data_directory_configures_undo_persistence() {
    let root = tempdir().unwrap();
    let data = tempdir().unwrap();
    let file = root.path().join("note.txt");
    fs::write(&file, "before").unwrap();

    let mut editor = Editor::new(Buffer::open(&file).unwrap()).unwrap();
    editor.set_data_directory(data.path().to_path_buf());
    type_text(&mut editor, " after");
    editor.handle_key(key("H-s"));

    let mut reopened = Editor::new(Buffer::open(&file).unwrap()).unwrap();
    reopened.set_data_directory(data.path().to_path_buf());
    reopened.handle_key(key("C-/"));
    assert_eq!(reopened.buffer().contents(), "before");
}
