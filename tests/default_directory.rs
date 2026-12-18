//! Per-buffer default-directory, like Emacs's buffer-local `default-directory` (dired-m7 L25):
//! set when a buffer is created, inherited by new buffers from the buffer you were in.

use std::{fs, path::Path};

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::{Key, KeyBase}};

fn press(editor: &mut Editor, keys: &str) { for key in keys.split(' ') { editor.handle_key(key.parse().unwrap()); } }
fn type_text(editor: &mut Editor, text: &str) { for character in text.chars() { editor.handle_key(Key::named(KeyBase::Char(character))); } }

fn find_file_prompt(editor: &mut Editor) -> String {
    press(editor, "C-x C-f");
    let prompt = editor.minibuffer().expect("find-file prompt").display_prompt;
    press(editor, "C-g");
    prompt
}

fn expects(prompt: &str, directory: &Path) -> bool { prompt.ends_with(&format!("Find file: {}/", directory.display())) }

#[test]
fn file_buffers_use_the_file_directory() {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("src")).unwrap();
    let file = root.path().join("src/main.rs");
    fs::write(&file, "fn main() {}\n").unwrap();
    let buffer = Buffer::open(&file).unwrap();
    assert_eq!(buffer.default_directory(), Some(root.path().join("src").as_path()));
    let mut editor = Editor::new(buffer).unwrap();
    let prompt = find_file_prompt(&mut editor);
    assert!(expects(&prompt, &root.path().join("src")), "{prompt}");
}

#[test]
fn dired_buffers_use_the_directory_they_show() {
    let root = tempfile::tempdir().unwrap();
    let shown = root.path().join("shown");
    fs::create_dir(&shown).unwrap();
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.dired(&shown);
    assert_eq!(editor.buffer().default_directory(), Some(shown.as_path()));
    let prompt = find_file_prompt(&mut editor);
    assert!(expects(&prompt, &shown), "{prompt}");
}

#[test]
fn new_buffers_inherit_the_directory_of_the_buffer_you_were_in() {
    let root = tempfile::tempdir().unwrap();
    let shown = root.path().join("shown");
    fs::create_dir(&shown).unwrap();
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.dired(&shown);
    press(&mut editor, "C-x b");
    type_text(&mut editor, "notes");
    press(&mut editor, "RET");
    assert_eq!(editor.buffer().name(), "notes");
    assert_eq!(editor.buffer().default_directory(), Some(shown.as_path()), "new buffer inherits dired's directory");
    let prompt = find_file_prompt(&mut editor);
    assert!(expects(&prompt, &shown), "{prompt}");
}

#[test]
fn switching_back_to_a_file_buffer_uses_its_own_directory() {
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("a.txt");
    fs::write(&file, "a").unwrap();
    let shown = root.path().join("shown");
    fs::create_dir(&shown).unwrap();
    let mut editor = Editor::new(Buffer::open(&file).unwrap()).unwrap();
    editor.dired(&shown);
    assert!(editor.switch_to_buffer("a.txt"));
    let prompt = find_file_prompt(&mut editor);
    assert!(expects(&prompt, root.path()), "{prompt}");
}
