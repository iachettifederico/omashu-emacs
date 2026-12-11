use std::str::FromStr;

use my_emacs::{buffer::Buffer, editor::Editor, keys::{Key, KeyBase}};

fn press(editor: &mut Editor, keys: &str) {
    for key in keys.split_whitespace() {
        editor.handle_key(Key::from_str(key).expect("valid key"));
    }
}

#[test]
fn split_select_delete_and_other_window_follow_recorded_commands() {
    let mut buffer = Buffer::new();
    buffer.insert_str("one\ntwo\nthree\nfour\n");
    buffer.set_point(0).unwrap();
    let mut editor = Editor::new(buffer).unwrap();

    press(&mut editor, "C-x 2");
    press(&mut editor, "C-n C-n");
    assert_eq!(editor.buffer().point_char_index(), 8);
    press(&mut editor, "C-x o");
    assert_eq!(editor.buffer().point_char_index(), 0, "each window restores its own point");
    press(&mut editor, "C-x 0");
    assert_eq!(editor.buffer().point_char_index(), 8, "deleting the selected bottom selects its sibling");
    press(&mut editor, "C-x 0");
    assert_eq!(editor.last_command_error().as_deref(), Some("Attempt to delete minibuffer or sole ordinary window"));
}

#[test]
fn other_window_switch_buffer_uses_a_new_right_window() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    assert!(editor.switch_to_buffer("*scratch*"));
    press(&mut editor, "C-x 4 b");
    for character in "other".chars() { editor.handle_key(Key::named(KeyBase::Char(character))); }
    press(&mut editor, "RET");
    assert_eq!(editor.buffer().name(), "other");
    press(&mut editor, "C-x o");
    assert_eq!(editor.buffer().name(), "*scratch*");
}
