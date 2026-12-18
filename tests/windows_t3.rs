use std::str::FromStr;

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::{Key, KeyBase}};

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

#[test]
fn winner_and_user_window_keys_report_recorded_messages() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.enable_winner_mode();
    press(&mut editor, "C-x 3 C-x 1 C-c <left>");
    assert_eq!(editor.echo_message(), "Winner undo (1 / 3)");
    press(&mut editor, "C-c <right>");
    assert_eq!(editor.echo_message(), "Winner undid undo");

    let mut empty = Editor::new(Buffer::new()).unwrap();
    empty.enable_winner_mode();
    press(&mut empty, "C-c <left>");
    assert_eq!(empty.echo_message(), "No further window configuration undo information");

    press(&mut editor, "H-<left>");
    assert_eq!(editor.last_command_error().as_deref(), Some("No window left from selected window"));
}

#[test]
fn window_layout_scales_split_proportions_and_enforces_minimums() {
    use omashu_emacs::windows::{Axis, Windows};

    let mut editor = Editor::new(Buffer::new()).unwrap();
    press(&mut editor, "C-x 3");
    assert_eq!(editor.window_layout(81, 24).iter().map(|window| window.edges).collect::<Vec<_>>(),
        vec![[0, 1, 41, 24], [41, 1, 81, 24]], "an 80-column half split rounds to 41/40 at 81 columns");
    assert_eq!(editor.window_layout(120, 36).iter().map(|window| window.edges).collect::<Vec<_>>(),
        vec![[0, 1, 60, 36], [60, 1, 120, 36]], "resizing after a split preserves its proportion");

    let mut windows = Windows::new("*scratch*", 0);
    windows.split_selected(Axis::Vertical, 80, 24).unwrap();
    windows.split_selected(Axis::Vertical, 80, 24).unwrap();
    windows.split_selected(Axis::Vertical, 80, 24).unwrap();
    assert_eq!(windows.split_selected(Axis::Vertical, 80, 24), Err("Window is too small for splitting".into()),
        "a 10-column window cannot be divided below the 10-column minimum");
    let mut short = Windows::new("*scratch*", 0);
    short.split_selected(Axis::Horizontal, 80, 24).unwrap();
    short.split_selected(Axis::Horizontal, 80, 24).unwrap();
    assert_eq!(short.split_selected(Axis::Horizontal, 80, 24), Err("Window is too small for splitting".into()),
        "a 6-line window cannot be divided below the 4-line minimum");
}
