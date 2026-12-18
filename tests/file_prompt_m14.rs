use std::{fs, path::Path};

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::{Key, KeyBase}};
use serde_json::Value;
use tempfile::tempdir;

fn key(notation: &str) -> Key { notation.parse().unwrap() }
fn press(editor: &mut Editor, keys: &str) { for notation in keys.split_whitespace() { editor.handle_key(key(notation)); } }
fn type_text(editor: &mut Editor, text: &str) { for character in text.chars() { editor.handle_key(Key::named(KeyBase::Char(character))); } }
fn recording(name: &str) -> Value {
    serde_json::from_str::<Value>(include_str!("../fixtures/file-prompt-m14.json"))
        .unwrap().as_array().unwrap().iter().find(|case| case["name"] == name).unwrap().clone()
}
fn candidates(snapshot: &Value) -> Vec<String> { snapshot["candidates"].as_array().unwrap().iter().map(|candidate| candidate.as_str().unwrap().to_owned()).collect() }
fn candidate_texts(editor: &Editor) -> Vec<String> { editor.minibuffer().unwrap().candidates.iter().map(|candidate| candidate.text.clone()).collect() }

fn file_editor(root: &Path) -> Editor {
    fs::create_dir(root.join("dir")).unwrap();
    fs::write(root.join("dir/inside.txt"), "inside\n").unwrap();
    Editor::new(Buffer::new()).unwrap()
}
fn start_file_prompt(editor: &mut Editor, root: &Path) {
    editor.set_current_default_directory(root.to_path_buf());
    press(editor, "C-x C-f");
}

#[test]
fn replays_file_prompt_return_recording() {
    let recorded = recording("file prompt RET enters a directory and RET visits a file");
    let directory = &recorded["snapshots"][0];
    let entered = &recorded["snapshots"][1];
    let file = &recorded["snapshots"][2];
    let temp = tempdir().unwrap();
    let mut editor = file_editor(temp.path());

    start_file_prompt(&mut editor, temp.path());
    type_text(&mut editor, "dir");
    assert_eq!(candidate_texts(&editor), candidates(directory));
    assert_eq!(editor.minibuffer().unwrap().candidates.iter().find(|candidate| candidate.selected).unwrap().text, directory["candidates"][directory["vertico_index"].as_u64().unwrap() as usize].as_str().unwrap());
    press(&mut editor, "RET");
    assert!(editor.minibuffer().unwrap().display_prompt.ends_with("/dir/"));
    assert_eq!(candidate_texts(&editor), candidates(entered));

    type_text(&mut editor, "inside.txt");
    assert_eq!(candidate_texts(&editor), candidates(file));
    press(&mut editor, "RET");
    assert_eq!(editor.buffer().contents(), recorded["final_buffer"].as_str().unwrap().replace('▮', ""));
}

#[test]
fn replays_file_prompt_delete_recording() {
    let recorded = recording("file prompt DEL deletes a directory component then one character");
    let directory = &recorded["snapshots"][0];
    let component_deleted = &recorded["snapshots"][1];
    let character = &recorded["snapshots"][2];
    let character_deleted = &recorded["snapshots"][3];
    let temp = tempdir().unwrap();
    let mut editor = file_editor(temp.path());

    start_file_prompt(&mut editor, temp.path());
    type_text(&mut editor, "dir/");
    assert_eq!(candidate_texts(&editor), candidates(directory));
    press(&mut editor, "DEL");
    assert!(editor.minibuffer().unwrap().display_prompt.ends_with('/'));
    assert_eq!(candidate_texts(&editor), candidates(component_deleted));
    type_text(&mut editor, "a");
    assert_eq!(candidate_texts(&editor), candidates(character));
    press(&mut editor, "DEL");
    assert_eq!(candidate_texts(&editor), candidates(character_deleted));
}

#[test]
fn replays_file_prompt_home_and_double_slash_shadowing() {
    let recorded = recording("file prompt tidies home and double slash shadowing");
    let home = &recorded["snapshots"][0];
    let root = &recorded["snapshots"][1];
    let mut editor = Editor::new(Buffer::new()).unwrap();

    start_file_prompt(&mut editor, Path::new("/nonexistent"));
    type_text(&mut editor, "~/");
    assert!(editor.minibuffer().unwrap().display_prompt.ends_with("~/"));
    assert!(!candidate_texts(&editor).is_empty(), "{} must complete from HOME", home["label"]);
    type_text(&mut editor, "/");
    assert!(editor.minibuffer().unwrap().display_prompt.ends_with("~//"));
    let visible = candidate_texts(&editor);
    assert_eq!(visible, candidates(root).into_iter().take(visible.len()).collect::<Vec<_>>());
}

#[test]
fn replays_file_prompt_meta_delete_recording() {
    let recorded = recording("file prompt M-DEL deletes a word or directory component");
    let input = &recorded["snapshots"][0];
    let word_deleted = &recorded["snapshots"][1];
    let component_deleted = &recorded["snapshots"][2];
    let temp = tempdir().unwrap();
    fs::create_dir(temp.path().join("dir")).unwrap();
    let mut editor = Editor::new(Buffer::new()).unwrap();

    start_file_prompt(&mut editor, temp.path());
    type_text(&mut editor, "dir/inside");
    assert!(editor.minibuffer().unwrap().display_prompt.ends_with(input["contents"].as_str().unwrap().trim_start_matches("<RUN>/m14-file-prompt/")));
    press(&mut editor, "M-DEL");
    assert!(editor.minibuffer().unwrap().display_prompt.ends_with("/dir/"));
    assert_eq!(candidate_texts(&editor), candidates(word_deleted));
    press(&mut editor, "M-DEL");
    assert!(editor.minibuffer().unwrap().display_prompt.ends_with('/'));
    assert_eq!(candidate_texts(&editor), candidates(component_deleted));
}
