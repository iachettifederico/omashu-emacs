use std::{fs, str::FromStr};

use omashu_emacs::{
    buffer::Buffer,
    editor::Editor,
    keys::{Key, KeyBase, Modifiers},
};
use tempfile::tempdir;

// Milestone 2, S8 ("Simple y/n only"): one question for all modified file buffers.
const SAVE_QUESTION: &str = "Save modified buffers before quitting? (y or n) ";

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

fn prompt(editor: &Editor) -> Option<String> {
    editor.minibuffer().map(|view| view.display_prompt)
}

#[test]
fn quit_on_unmodified_buffer_exits_at_once() {
    let (_directory, _path, mut editor) = file_editor("hello\n");
    assert!(!editor.should_quit());
    press(&mut editor, "C-x C-c");
    assert!(editor.should_quit());
    assert_eq!(prompt(&editor), None);
}

#[test]
fn quit_on_modified_buffer_asks_once() {
    let (_directory, path, mut editor) = file_editor("hello\n");
    type_char(&mut editor, 'x');

    press(&mut editor, "C-x C-c");
    assert!(!editor.should_quit());
    assert_eq!(prompt(&editor).as_deref(), Some(SAVE_QUESTION));
    assert_eq!(fs::read_to_string(&path).unwrap(), "hello\n", "asking must not save");
}

#[test]
fn answering_y_saves_every_modified_file_buffer_and_quits() {
    let directory = tempdir().unwrap();
    let first = directory.path().join("first.txt");
    let second = directory.path().join("second.txt");
    fs::write(&first, "one\n").unwrap();
    fs::write(&second, "two\n").unwrap();
    let mut editor = Editor::new(Buffer::open(&first).unwrap()).unwrap();
    type_char(&mut editor, 'a');
    editor.find_file(&second).unwrap();
    type_char(&mut editor, 'b');

    press(&mut editor, "C-x C-c");
    type_char(&mut editor, 'y');

    assert!(editor.should_quit());
    assert_eq!(fs::read_to_string(&first).unwrap(), "aone\n");
    assert_eq!(fs::read_to_string(&second).unwrap(), "btwo\n");
}

#[test]
fn answering_n_quits_without_saving() {
    let (_directory, path, mut editor) = file_editor("hello\n");
    type_char(&mut editor, 'x');

    press(&mut editor, "C-x C-c");
    type_char(&mut editor, 'n');

    assert!(editor.should_quit());
    assert_eq!(fs::read_to_string(&path).unwrap(), "hello\n");
}

#[test]
fn c_g_cancels_quitting() {
    let (_directory, path, mut editor) = file_editor("hello\n");
    type_char(&mut editor, 'x');

    press(&mut editor, "C-x C-c");
    press(&mut editor, "C-g");

    assert!(!editor.should_quit());
    assert_eq!(prompt(&editor), None);
    assert_eq!(editor.echo_message(), "Quit");
    assert_eq!(fs::read_to_string(&path).unwrap(), "hello\n");
    type_char(&mut editor, 'y');
    assert_eq!(editor.buffer().line_text(0).unwrap(), "xyhello", "editing resumes after cancel");
}

#[test]
fn other_keys_keep_the_question_open() {
    let (_directory, _path, mut editor) = file_editor("hello\n");
    type_char(&mut editor, 'x');

    press(&mut editor, "C-x C-c");
    type_char(&mut editor, 'z');

    assert!(!editor.should_quit());
    assert_eq!(prompt(&editor).as_deref(), Some(SAVE_QUESTION));
    assert_eq!(editor.echo_message(), "Please answer y or n");
}

#[cfg(unix)]
#[test]
fn failed_save_on_y_reports_and_stays_open() {
    use std::os::unix::fs::PermissionsExt;

    let directory = tempdir().unwrap();
    let path = directory.path().join("file.txt");
    fs::write(&path, "hello\n").unwrap();
    let mut editor = Editor::new(Buffer::open(&path).unwrap()).unwrap();
    type_char(&mut editor, 'x');
    fs::set_permissions(directory.path(), fs::Permissions::from_mode(0o500)).unwrap();

    press(&mut editor, "C-x C-c");
    type_char(&mut editor, 'y');

    fs::set_permissions(directory.path(), fs::Permissions::from_mode(0o700)).unwrap();
    assert!(!editor.should_quit(), "a failed save must not quit");
    assert!(!editor.echo_message().is_empty(), "the save error is shown");
    assert_eq!(fs::read_to_string(&path).unwrap(), "hello\n");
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
