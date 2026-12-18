use std::{fs, path::Path, str::FromStr};

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::{Key, KeyBase}};
use serde_json::Value;

fn press(editor: &mut Editor, keys: &str) { for key in keys.split(' ') { editor.handle_key(Key::from_str(key).unwrap()); } }
fn type_text(editor: &mut Editor, text: &str) { for character in text.chars() { editor.handle_key(Key::named(if character == '\n' { KeyBase::Return } else { KeyBase::Char(character) })); } }
fn fixture() -> Vec<Value> { serde_json::from_str(include_str!("../fixtures/parent-directories.json")).unwrap() }
fn normalized(value: &str, root: &Path) -> String { value.replace("<ROOT>", &root.display().to_string()) }

fn tree(root: &Path, directory: &Path, directories: &mut Vec<String>, files: &mut Vec<String>) {
    for entry in fs::read_dir(directory).unwrap() {
        let entry = entry.unwrap(); let path = entry.path(); let relative = path.strip_prefix(root).unwrap().to_string_lossy().into_owned();
        if path.is_dir() { directories.push(relative); tree(root, &path, directories, files); } else { files.push(relative); }
    }
}

fn assert_snapshot(case: &Value, key: &str, root: &Path) {
    let mut directories = Vec::new(); let mut files = Vec::new(); tree(root, root, &mut directories, &mut files); directories.sort(); files.sort();
    let expected = &case[key];
    assert_eq!(directories, expected["directories"].as_array().unwrap().iter().map(|value| value.as_str().unwrap()).collect::<Vec<_>>(), "{} {key} directories", case["name"]);
    assert_eq!(files, expected["files"].as_array().unwrap().iter().map(|value| value.as_str().unwrap()).collect::<Vec<_>>(), "{} {key} files", case["name"]);
}

#[test]
fn replays_every_parent_directory_recording_through_ivy_find_file() {
    let cases = fixture();
    assert_eq!(cases.len(), 4);
    for case in &cases {
        let root = tempfile::tempdir().unwrap();
        let name = case["name"].as_str().unwrap();
        if name == "new file keeps existing parent" { fs::create_dir(root.path().join("existing")).unwrap(); }
        if name == "regular file parent reports an error" { fs::write(root.path().join("not-a-directory"), "parent").unwrap(); }
        let path = match name {
            "creates missing parent on visit" => "a/b/c.rb",
            "new file keeps existing parent" => "existing/new.rb",
            "creates every nested parent on visit" => "one/two/three/four.rb",
            "regular file parent reports an error" => "not-a-directory/child.rb",
            _ => unreachable!(),
        };
        let mut editor = Editor::new(Buffer::new()).unwrap();
        editor.set_current_default_directory(root.path().to_path_buf());
        press(&mut editor, "C-x C-f"); type_text(&mut editor, path); press(&mut editor, "RET");

        let expected_error = case["error"].as_str().map(|value| normalized(value, root.path()));
        let expected_visit_echo = normalized(case["echo_after_visit"].as_str().unwrap(), root.path());
        assert_eq!(editor.echo_message(), expected_error.as_deref().unwrap_or(&expected_visit_echo), "{name} visit echo");
        assert_snapshot(case, "after_visit", root.path());
        if expected_error.is_none() {
            assert_eq!(editor.buffer().name(), case["buffer_name"].as_str().unwrap(), "{name} buffer name");
            assert_eq!(editor.buffer().file_path().map(|path| path.to_path_buf()), Some(std::path::PathBuf::from(normalized(case["visited_path"].as_str().unwrap(), root.path()))), "{name} visited path");
            press(&mut editor, "C-x C-s");
            assert_snapshot(case, "after_save", root.path());
        }
    }
}
