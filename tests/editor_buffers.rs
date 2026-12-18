use std::{fs, str::FromStr};

use omashu_emacs::{
    buffer::Buffer,
    editor::Editor,
    keys::{Key, KeyBase},
};
use tempfile::tempdir;

fn key(notation: &str) -> Key {
    Key::from_str(notation).unwrap()
}

fn press(editor: &mut Editor, sequence: &str) {
    for notation in sequence.split(' ') {
        editor.handle_key(key(notation));
    }
}

#[test]
fn editing_and_saving_apply_only_to_the_current_buffer() {
    let directory = tempdir().unwrap();
    let first = directory.path().join("first.txt");
    let second = directory.path().join("second.txt");
    let mut editor = Editor::new(Buffer::open(&first).unwrap()).unwrap();

    editor.find_file(&second).unwrap();
    editor.handle_key(Key::named(KeyBase::Char('b')));
    assert!(editor.switch_to_buffer("first.txt"));
    editor.handle_key(Key::named(KeyBase::Char('a')));
    assert_eq!(editor.buffer().line_text(0).as_deref(), Some("a"));

    press(&mut editor, "C-x C-s");
    assert_eq!(fs::read_to_string(&first).unwrap(), "a");
    assert!(!second.exists());
    assert!(editor.switch_to_buffer("second.txt"));
    assert_eq!(editor.buffer().line_text(0).as_deref(), Some("b"));
    press(&mut editor, "C-x C-s");
    assert_eq!(fs::read_to_string(&second).unwrap(), "b");
}

#[test]
fn quit_warns_for_a_modified_non_current_file_buffer() {
    let directory = tempdir().unwrap();
    let first = directory.path().join("first.txt");
    let second = directory.path().join("second.txt");
    let mut editor = Editor::new(Buffer::open(&first).unwrap()).unwrap();

    editor.handle_key(Key::named(KeyBase::Char('a')));
    editor.find_file(&second).unwrap();
    press(&mut editor, "C-x C-c");

    // A modified file buffer that is not current still triggers the save question (S8).
    assert!(!editor.should_quit());
    assert_eq!(
        editor.minibuffer().map(|view| view.display_prompt).as_deref(),
        Some("Save modified buffers before quitting? (y or n) ")
    );
}
