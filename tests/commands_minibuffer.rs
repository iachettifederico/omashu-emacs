use std::{fs, str::FromStr};

use my_emacs::{buffer::Buffer, editor::Editor, keys::{Key, KeyBase}};
use tempfile::tempdir;

fn key(notation: &str) -> Key { Key::from_str(notation).unwrap() }
fn press(editor: &mut Editor, keys: &str) { for key_name in keys.split(' ') { editor.handle_key(key(key_name)); } }
fn type_text(editor: &mut Editor, text: &str) { for ch in text.chars() { editor.handle_key(Key::named(KeyBase::Char(ch))); } }
fn file_editor(path: &std::path::Path) -> Editor { Editor::new(Buffer::open(path).unwrap()).unwrap() }

#[test]
fn mx_runs_builtin_and_ruby_commands() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.eval("Editor.command(:ruby_command) { Editor.insert('ruby') }", "test.rb");
    assert_eq!(editor.echo_message(), "");
    press(&mut editor, "M-x");
    let view = editor.minibuffer().unwrap();
    assert_eq!(view.display_prompt, "16   M-x ");
    type_text(&mut editor, "ruby_command");
    assert_eq!(editor.minibuffer().unwrap().candidates[0].text, "ruby_command");
    press(&mut editor, "RET");
    assert_eq!(editor.buffer().line_text(0).as_deref(), Some("ruby"));
    press(&mut editor, "M-x");
    type_text(&mut editor, "newline");
    press(&mut editor, "RET");
    assert_eq!(editor.buffer().line_count(), 2);
}

#[test]
fn find_file_completes_navigates_and_reuses_buffers() {
    let directory = tempdir().unwrap();
    fs::write(directory.path().join("alpha.txt"), "alpha").unwrap();
    fs::create_dir(directory.path().join("dir")).unwrap();
    fs::write(directory.path().join("dir/inside.txt"), "inside").unwrap();
    let current = directory.path().join("current.txt");
    fs::write(&current, "current").unwrap();
    let mut editor = file_editor(&current);

    press(&mut editor, "C-x C-f");
    let view = editor.minibuffer().unwrap();
    assert_eq!(view.display_prompt, format!("5    Find file: {}/", directory.path().display()));
    assert_eq!(view.candidates.iter().map(|line| line.text.as_str()).collect::<Vec<_>>(), vec!["./", "../", "dir/", "alpha.txt", "current.txt"]);
    type_text(&mut editor, "alpha");
    press(&mut editor, "RET");
    assert_eq!(editor.buffer().line_text(0).as_deref(), Some("alpha"));
    press(&mut editor, "C-x C-f");
    type_text(&mut editor, "alpha.txt");
    press(&mut editor, "RET");
    assert_eq!(editor.buffer_names().iter().filter(|name| name.as_str() == "alpha.txt").count(), 1);

    press(&mut editor, "C-x C-f");
    type_text(&mut editor, "dir");
    press(&mut editor, "RET");
    assert_eq!(editor.minibuffer().unwrap().display_prompt, format!("3    Find file: {}/dir/", directory.path().display()));
    press(&mut editor, "DEL");
    assert_eq!(editor.minibuffer().unwrap().display_prompt, format!("5    Find file: {}/", directory.path().display()));

    type_text(&mut editor, "new.txt");
    press(&mut editor, "RET");
    assert_eq!(editor.buffer().file_path(), Some(directory.path().join("new.txt").as_path()));
    assert!(!directory.path().join("new.txt").exists());
}

#[test]
fn switch_to_buffer_uses_other_as_default_and_creates_named_buffers() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.find_file("other.txt").unwrap();
    assert!(editor.switch_to_buffer("*scratch*"));
    press(&mut editor, "C-x b");
    let view = editor.minibuffer().unwrap();
    assert_eq!(view.display_prompt, "3    Switch to buffer (default other.txt): ");
    assert_eq!(view.candidates.iter().map(|line| line.text.as_str()).collect::<Vec<_>>(), vec!["*scratch*", "other.txt", "*Messages*"]);
    assert!(view.candidates[1].selected);
    press(&mut editor, "RET");
    assert_eq!(editor.buffer().name(), "other.txt");
    press(&mut editor, "C-x b");
    type_text(&mut editor, "new buffer");
    press(&mut editor, "RET");
    assert_eq!(editor.buffer().name(), "new buffer");
    assert!(editor.buffer().file_path().is_none());
}

#[test]
fn quit_resumed_ruby_errors_are_echoed_after_keyboard_quit() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.eval("Editor.command(:fail_after_read) { begin; Editor.read_string('Value: '); rescue Editor::Quit; end; raise 'boom' }\nEditor.bind('C-c f', :fail_after_read)", "test.rb");
    press(&mut editor, "C-c f C-g");
    assert_eq!(editor.echo_message(), "RuntimeError: boom");
}
