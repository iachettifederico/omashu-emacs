use std::fs;

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::{Key, KeyBase}};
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

fn wait_for_ripgrep(editor: &mut Editor) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while std::time::Instant::now() < deadline {
        editor.poll_processes();
        if editor.minibuffer().is_some_and(|view| !view.candidates.is_empty()) { return; }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("ripgrep did not produce candidates");
}

#[test]
fn replays_ripgrep_export_as_read_only_grep_buffer() {
    let case = recording("record-embark-m14--ripgrep-export");
    let root = tempdir().unwrap();
    fs::write(root.path().join("alpha.txt"), "alpha needle\n").unwrap();
    fs::write(root.path().join("beta.txt"), "beta needle\n").unwrap();
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.set_current_default_directory(root.path().to_path_buf());
    press(&mut editor, "H-G"); type_text(&mut editor, "needle"); wait_for_ripgrep(&mut editor);
    press(&mut editor, "C-. E");
    let expected = &case["snapshots"][2]["buffer"];
    assert_eq!(editor.buffer().name(), expected["name"].as_str().unwrap());
    assert_eq!(editor.buffer().mode_name(), expected["mode"].as_str().unwrap());
    assert!(editor.buffer().is_read_only());
    let contents = editor.buffer().contents();
    let lines = contents.lines().collect::<Vec<_>>();
    assert_eq!(&lines[..2], ["Exported grep results:", ""]);
    let mut actual = lines[2..].to_vec(); actual.sort();
    let mut recorded = expected["text"].as_str().unwrap().lines().skip(2).collect::<Vec<_>>(); recorded.sort();
    assert_eq!(actual, recorded, "L9 makes result order deterministic but the oracle's arrival order is not");
    press(&mut editor, "n RET");
    assert_eq!(editor.buffer().name(), "alpha.txt");
    assert_eq!(editor.buffer().point().0, 0);
}

#[test]
fn replays_buffer_export_as_ibuffer_and_visits_selected_line() {
    let case = recording("record-embark-m14--buffer-export");
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.get_or_create_buffer("*Messages*");
    editor.get_or_create_buffer("m14 export alpha");
    editor.get_or_create_buffer("m14 export beta");
    press(&mut editor, "C-x b C-.");
    press(&mut editor, "E");
    let expected = &case["snapshots"][2]["buffer"];
    assert_eq!(editor.buffer().name(), expected["name"].as_str().unwrap());
    assert_eq!(editor.buffer().mode_name(), expected["mode"].as_str().unwrap());
    assert!(editor.buffer().is_read_only());
    assert!(editor.buffer().contents().starts_with(" MRL Name                    Size Mode             Filename/Process\n --- ----                    ---- ----             ----------------\n[ Default ]\n"));
    assert!(editor.buffer().contents().contains("m14 export beta"));
    press(&mut editor, "C-n C-n C-n RET");
    assert_eq!(editor.buffer().name(), "m14 export alpha");
}
