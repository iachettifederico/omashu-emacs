use std::str::FromStr;

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::{Key, KeyBase}};
use serde_json::Value;

fn key(notation: &str) -> Key { Key::from_str(notation).expect("valid recorded key") }
fn press(editor: &mut Editor, notation: &str) { editor.handle_key(key(notation)); }
fn type_text(editor: &mut Editor, text: &str) {
    for character in text.chars() { editor.handle_key(Key::named(KeyBase::Char(character))); }
}
fn fixture(name: &str) -> Value {
    serde_json::from_str::<Vec<Value>>(include_str!("../fixtures/undo-amalgamation.json")).unwrap()
        .into_iter().find(|case| case["name"] == name).unwrap()
}
fn snapshot<'a>(case: &'a Value, label: &str) -> &'a str {
    case["snapshots"].as_array().unwrap().iter().find(|snapshot| snapshot["label"] == label).unwrap()["contents"].as_str().unwrap()
}

#[test]
fn replays_the_recorded_twenty_character_self_insert_limit() {
    let case = fixture("45 inserts split at 20");
    let mut editor = Editor::new(Buffer::new()).unwrap();
    type_text(&mut editor, snapshot(&case, "after"));
    for label in ["one", "two", "three"] {
        press(&mut editor, "C-/");
        assert_eq!(editor.buffer().contents(), snapshot(&case, label), "{} after {label} undo", case["name"]);
    }
}

#[test]
fn replays_the_recorded_cursor_motion_undo_boundary() {
    let case = fixture("cursor motion breaks amalgamation");
    let mut editor = Editor::new(Buffer::new()).unwrap();
    type_text(&mut editor, "aaaaaaaaaaaaaaaaaaaa");
    press(&mut editor, "<left>");
    type_text(&mut editor, "b");
    press(&mut editor, "C-/");
    assert_eq!(editor.buffer().contents(), snapshot(&case, "undo"), "{}", case["name"]);
}
