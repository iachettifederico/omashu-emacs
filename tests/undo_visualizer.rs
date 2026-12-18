use std::str::FromStr;

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::{Key, KeyBase}};
use serde_json::Value;

fn key(notation: &str) -> Key { Key::from_str(notation).unwrap() }
fn press(editor: &mut Editor, keys: &str) { for notation in keys.split_whitespace() { editor.handle_key(key(notation)); } }
fn type_text(editor: &mut Editor, text: &str) { for character in text.chars() { editor.handle_key(Key::named(KeyBase::Char(character))); } }
fn fixture() -> Value { serde_json::from_str(include_str!("../fixtures/undo-visualizer.json")).unwrap() }
fn snapshot<'a>(case: &'a Value, label: &str) -> &'a Value {
    case["snapshots"].as_array().unwrap().iter().find(|snapshot| snapshot["label"] == label).unwrap()
}

#[test]
fn replays_recorded_visualizer_tree_navigation_and_quit() {
    let fixture = fixture();
    let case = fixture.as_array().unwrap().iter().find(|case| case["name"] == "quit keeps selected state").unwrap();
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.set_frame_size(80, 24);
    type_text(&mut editor, "a");
    press(&mut editor, "C-/");
    type_text(&mut editor, "b");

    press(&mut editor, "C-x u");
    for label in ["open", "p", "b", "n", "f", "redo-branch"] {
        if label == "f" { press(&mut editor, "p f"); }
        else if label == "redo-branch" { press(&mut editor, "n"); }
        else if label != "open" { press(&mut editor, label); }
        let expected = snapshot(case, label);
        assert_eq!(editor.buffer().contents(), expected["tree"].as_str().unwrap(), "tree after {label}");
        assert_eq!(editor.buffer().point_char_index() + 1, expected["tree_point"].as_u64().unwrap() as usize, "tree point after {label}");
        let source = expected["source"].as_str().unwrap();
        assert!(editor.switch_to_buffer("*scratch*"));
        assert_eq!(editor.buffer().contents(), source, "source after {label}");
        assert!(editor.switch_to_buffer("*undo-tree*"));
    }
    press(&mut editor, "q");
    assert_eq!(editor.buffer().contents(), case["after_quit"].as_str().unwrap());
    assert_eq!(editor.buffer().point_char_index() + 1, case["after_quit_point"].as_u64().unwrap() as usize);
    assert!(!editor.buffer_names().iter().any(|name| name == "*undo-tree*"));
}

#[test]
fn visualizer_draws_a_linear_history_in_linear_time() {
    use std::time::Instant;

    let mut editor = Editor::new(Buffer::new()).unwrap();
    for index in 0..200 {
        type_text(&mut editor, &char::from_u32('a' as u32 + (index % 26) as u32).unwrap().to_string());
        press(&mut editor, "C-a");
        press(&mut editor, "C-e");
    }
    let started = Instant::now();
    press(&mut editor, "C-x u");
    assert!(started.elapsed().as_millis() < 100, "visualizer took {:?}", started.elapsed());
}

#[test]
fn control_q_aborts_to_the_visualizer_opening_state() {
    let fixture = fixture();
    let case = fixture.as_array().unwrap().iter().find(|case| case["name"] == "abort restores opening state").unwrap();
    let mut editor = Editor::new(Buffer::new()).unwrap();
    type_text(&mut editor, "a");
    press(&mut editor, "C-/");
    type_text(&mut editor, "b");
    // The recording reopens after the first visualizer chose the older branch.
    press(&mut editor, "C-x u p f n q");
    press(&mut editor, "C-x u p C-q");
    assert_eq!(editor.buffer().contents(), case["after_abort"].as_str().unwrap());
    assert_eq!(editor.buffer().point_char_index() + 1, case["after_abort_point"].as_u64().unwrap() as usize);
}

#[test]
fn control_q_restores_the_opening_redo_branch() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    type_text(&mut editor, "a");
    press(&mut editor, "C-/");
    type_text(&mut editor, "b");
    press(&mut editor, "C-x u p f n C-q");
    press(&mut editor, "C-/ C-?");
    assert_eq!(editor.buffer().contents(), "b");
}
