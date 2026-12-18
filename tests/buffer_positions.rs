use std::str::FromStr;

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::{Key, KeyBase}};
use serde_json::Value;
use tempfile::tempdir;

fn press(editor: &mut Editor, keys: &str) {
    for key in keys.split_whitespace() {
        editor.handle_key(Key::from_str(key).expect("recorded key is valid"));
    }
}

fn type_text(editor: &mut Editor, text: &str) {
    for character in text.chars() {
        if character == '\n' { press(editor, "RET"); }
        else { editor.handle_key(Key::named(KeyBase::Char(character))); }
    }
}

fn switch_to(editor: &mut Editor, name: &str) {
    if editor.switch_to_buffer(name) { return; }
    press(editor, "C-x b");
    type_text(editor, name);
    press(editor, "RET");
}

fn expected_case<'a>(recorded: &'a [Value], name: &str) -> &'a Value {
    recorded.iter().find(|case| case["name"] == name).expect("recorded case")
}

fn assert_snapshot(editor: &Editor, case: &Value, label: &str) {
    let expected = case["snapshots"].as_array().unwrap().iter()
        .find(|snapshot| snapshot["label"] == label).expect("recorded snapshot");
    let actual: Vec<Value> = editor.window_layout(80, 24).into_iter().map(|window| serde_json::json!({
        "buffer": window.buffer,
        "edges": window.edges,
        "selected": window.selected,
        "point": window.point,
    })).collect();
    assert_eq!(Value::Array(actual), expected["windows"], "{} / {label}", case["name"]);
}

fn new_editor() -> Editor { Editor::new(Buffer::new()).unwrap() }

fn setup_a_and_b(editor: &mut Editor) {
    switch_to(editor, "position-A");
    type_text(editor, "one\ntwo\nthree\nfour\n");
    press(editor, "C-<");
    switch_to(editor, "position-B");
    type_text(editor, "alpha\nbeta\ngamma\ndelta\n");
    press(editor, "C-<");
    switch_to(editor, "position-A");
    assert_eq!(editor.buffer().contents(), "one\ntwo\nthree\nfour\n", "fixture setup writes A");
    assert_eq!(editor.buffer().point_char_index(), 0, "fixture setup starts A at point-min");
}

#[test]
fn replays_every_recorded_buffer_position_case_through_editor_api() {
    let recorded: Vec<Value> = serde_json::from_str(&std::fs::read_to_string("fixtures/buffer-positions.json").unwrap()).unwrap();
    assert_eq!(recorded.len(), 5, "every S11 recording must have a public-API replay");

    let case = expected_case(&recorded, "switch-to-buffer restores the unshown buffer point");
    let mut editor = new_editor();
    setup_a_and_b(&mut editor);
    press(&mut editor, "C-n C-n");
    assert_eq!(editor.buffer().point_char_index(), 8, "A moves before switching");
    switch_to(&mut editor, "position-B");
    assert_eq!(editor.buffer().point_char_index(), 0, "B starts at point-min");
    press(&mut editor, "C-n C-n C-n");
    assert_eq!(editor.buffer().point_char_index(), 17, "B moves independently");
    switch_to(&mut editor, "position-A");
    assert_eq!(editor.buffer().point_char_index(), 8, "switch-to-buffer restores A's buffer point");
    assert_snapshot(&editor, case, "back-at-a");

    let case = expected_case(&recorded, "two windows retain separate points after one switches buffers");
    let mut editor = new_editor();
    setup_a_and_b(&mut editor);
    press(&mut editor, "C-x 3 C-n C-n");
    switch_to(&mut editor, "position-B");
    press(&mut editor, "C-n C-n C-n");
    switch_to(&mut editor, "position-A");
    assert_snapshot(&editor, case, "top-back-at-a");
    press(&mut editor, "C-x o C-n");
    assert_snapshot(&editor, case, "bottom-still-has-its-own-point");

    let case = expected_case(&recorded, "switch-to-buffer shown in another window uses that window point");
    let mut editor = new_editor();
    setup_a_and_b(&mut editor);
    press(&mut editor, "C-x 3 C-x o");
    switch_to(&mut editor, "position-B");
    press(&mut editor, "C-n C-n");
    press(&mut editor, "C-x o C-n C-n");
    switch_to(&mut editor, "position-B");
    assert_snapshot(&editor, case, "selected-b-shown-in-other-window");
    press(&mut editor, "C-x o");
    assert_snapshot(&editor, case, "other-window-b-keeps-its-point");

    let case = expected_case(&recorded, "kill and revisit a file restores save-place");
    let directory = tempdir().unwrap();
    let file = directory.path().join("alpha.txt");
    std::fs::write(&file, "alpha\n").unwrap();
    let mut editor = new_editor();
    editor.set_data_directory(directory.path().join("data"));
    editor.find_file(&file).unwrap();
    press(&mut editor, "C->");
    assert!(editor.kill_current_buffer());
    editor.find_file(&file).unwrap();
    assert_snapshot(&editor, case, "revisited-file");

    let case = expected_case(&recorded, "switch-to-buffer-other-window preserves both window points");
    let mut editor = new_editor();
    setup_a_and_b(&mut editor);
    press(&mut editor, "C-n C-f C-f C-f");
    switch_to(&mut editor, "position-B");
    press(&mut editor, "C-n C-n");
    switch_to(&mut editor, "position-A");
    press(&mut editor, "C-x 4 b");
    type_text(&mut editor, "position-B");
    press(&mut editor, "RET");
    assert_snapshot(&editor, case, "b-in-other-window");
    press(&mut editor, "C-x o");
    assert_snapshot(&editor, case, "a-still-has-its-point");

}
