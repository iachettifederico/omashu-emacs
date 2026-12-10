use std::{fs, str::FromStr};

use my_emacs::{
    buffer::Buffer,
    editor::Editor,
    keys::{Key, KeyBase, Modifiers},
};
use tempfile::tempdir;

const MODIFIED_WARNING: &str = "Buffer modified; C-x C-s to save, or C-x C-c again to quit without saving";

fn key(notation: &str) -> Key {
    Key::from_str(notation).expect("valid key notation")
}

fn press(editor: &mut Editor, sequence: &str) {
    for notation in sequence.split(' ') {
        editor.handle_key(key(notation));
    }
}

fn type_char(editor: &mut Editor, character: char) {
    editor.handle_key(Key::new(Modifiers::default(), KeyBase::Char(character)));
}

fn file_editor(contents: &str) -> (tempfile::TempDir, std::path::PathBuf, Editor) {
    let directory = tempdir().unwrap();
    let path = directory.path().join("file.txt");
    fs::write(&path, contents).unwrap();
    let editor = Editor::new(Buffer::open(&path).unwrap()).unwrap();
    (directory, path, editor)
}

#[test]
fn quit_on_unmodified_buffer_exits_at_once() {
    let (_directory, _path, mut editor) = file_editor("hello\n");
    assert!(!editor.should_quit());
    press(&mut editor, "C-x C-c");
    assert!(editor.should_quit());
}

#[test]
fn quit_on_modified_buffer_warns_then_second_press_quits() {
    let (_directory, path, mut editor) = file_editor("hello\n");
    type_char(&mut editor, 'x');

    press(&mut editor, "C-x C-c");
    assert!(!editor.should_quit());
    assert_eq!(editor.echo_message(), MODIFIED_WARNING);

    press(&mut editor, "C-x C-c");
    assert!(editor.should_quit());
    assert_eq!(fs::read_to_string(&path).unwrap(), "hello\n", "quitting must not save");
}

#[test]
fn another_command_cancels_quit_confirmation() {
    let (_directory, _path, mut editor) = file_editor("hello\n");
    type_char(&mut editor, 'x');
    press(&mut editor, "C-x C-c");
    type_char(&mut editor, 'y');

    press(&mut editor, "C-x C-c");
    assert!(!editor.should_quit());
    assert_eq!(editor.echo_message(), MODIFIED_WARNING);
}

#[test]
fn quit_after_saving_exits_at_once() {
    let (_directory, path, mut editor) = file_editor("hello\n");
    type_char(&mut editor, 'x');
    press(&mut editor, "C-x C-s");
    assert_eq!(fs::read_to_string(&path).unwrap(), "xhello\n");

    press(&mut editor, "C-x C-c");
    assert!(editor.should_quit());
}

#[test]
fn space_self_inserts() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    type_char(&mut editor, 'a');
    press(&mut editor, "SPC");
    type_char(&mut editor, 'b');
    assert_eq!(editor.buffer().line_text(0).unwrap(), "a b");
}

#[test]
fn keyboard_quit_echoes_quit_and_cancels_prefix() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    press(&mut editor, "C-x");
    assert_eq!(editor.echo_message(), "C-x-");
    press(&mut editor, "C-g");
    assert_eq!(editor.echo_message(), "Quit");
    type_char(&mut editor, 'a');
    assert_eq!(editor.buffer().line_text(0).unwrap(), "a");
}
