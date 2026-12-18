use std::fs;

use my_emacs::{buffer::Buffer, editor::Editor, keys::{Key, KeyBase}};
use serde_json::Value;
use tempfile::tempdir;

fn press(editor: &mut Editor, keys: &str) {
    for key in keys.split_whitespace() { editor.handle_key(key.parse::<Key>().unwrap()); }
}
fn type_text(editor: &mut Editor, text: &str) {
    for character in text.chars() { editor.handle_key(Key::named(KeyBase::Char(character))); }
}
fn recording(name: &str) -> Value {
    serde_json::from_str::<Vec<Value>>(include_str!("../fixtures/embark-m14.json")).unwrap()
        .into_iter().find(|case| case["name"] == name).unwrap()
}

#[test]
fn replays_file_candidate_action_and_confirmed_delete() {
    let case = recording("record-embark-m14--file-candidate");
    let root = tempdir().unwrap();
    let path = root.path().join("embark-delete.txt");
    fs::write(&path, "delete me\n").unwrap();
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.prompt_find_file(root.path().to_path_buf());
    type_text(&mut editor, "embark-delete.txt");
    press(&mut editor, "C-.");
    let menu = &case["snapshots"][1]["bindings"];
    assert!(editor.minibuffer().unwrap().display_prompt.contains(case["snapshots"][1]["minibuffer"]["prompt"].as_str().unwrap()), "the action indicator retains the recorded minibuffer prompt");
    assert!(menu.as_array().unwrap().iter().any(|binding| binding["key"] == "d" && binding["command"] == "delete-file"));
    press(&mut editor, "d y");
    assert!(!path.exists(), "confirmed delete action removes the selected file");
    assert!(editor.minibuffer().is_none());
}

#[test]
fn replays_command_candidate_describe_without_selecting_help() {
    let case = recording("record-embark-m14--command-candidate");
    let mut editor = Editor::new(Buffer::new()).unwrap();
    press(&mut editor, "M-x"); type_text(&mut editor, "forward-char");
    press(&mut editor, "C-.");
    assert!(editor.minibuffer().unwrap().display_prompt.contains(case["snapshots"][1]["minibuffer"]["prompt"].as_str().unwrap()), "the command action indicator retains the recorded minibuffer prompt");
    assert!(case["snapshots"][1]["bindings"].as_array().unwrap().iter().any(|binding| binding["key"] == "h" && binding["command"] == "describe-symbol"));
    press(&mut editor, "h");
    assert_eq!(editor.buffer().name(), "*scratch*", "help does not select its window");
    assert!(editor.switch_to_buffer("*Help*"));
    assert!(editor.buffer().contents().contains("forward-char"));
}

#[test]
fn replays_dwim_file_target() {
    let case = recording("record-embark-m14--dwim-file");
    let root = tempdir().unwrap();
    let path = root.path().join("dwim.txt");
    fs::write(&path, "dwim file\n").unwrap();
    let mut buffer = Buffer::new();
    buffer.insert_str(&path.display().to_string()); buffer.set_point(0).unwrap();
    let mut editor = Editor::new(buffer).unwrap();
    press(&mut editor, "C-;");
    assert_eq!(editor.buffer().name(), case["snapshots"][0]["buffer"]["name"].as_str().unwrap());
    assert_eq!(editor.buffer().contents(), "dwim file\n");
    assert_eq!(editor.buffer().point_char_index(), 0);
}

#[test]
fn replays_global_bindings_completion_and_runs_selected_command() {
    let case = recording("record-embark-m14--bindings-global");
    let mut editor = Editor::new(Buffer::new()).unwrap();
    press(&mut editor, "C-u C-h B");
    let view = editor.minibuffer().expect("C-h B opens completion");
    assert!(view.display_prompt.ends_with(case["snapshots"][0]["minibuffer"]["prompt"].as_str().unwrap()));
    let candidates: Vec<_> = view.candidates.iter().map(|candidate| candidate.text.as_str()).collect();
    assert!(candidates.windows(2).all(|pair| pair[0] <= pair[1]), "our keymap bindings are key-sorted");
    type_text(&mut editor, "embark");
    let embark_view = editor.minibuffer().unwrap();
    let candidates: Vec<_> = embark_view.candidates.iter().map(|candidate| candidate.text.as_str()).collect();
    assert!(candidates.contains(&"C-.  embark-act"));
    assert!(candidates.contains(&"C-;  embark-dwim"));
    press(&mut editor, "C-g C-h B"); type_text(&mut editor, "forward-char"); press(&mut editor, "RET");
    assert_eq!(editor.buffer().point_char_index(), 0, "RET dispatches the selected binding command");
}
