use std::str::FromStr;

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::{Key, KeyBase}};

fn key(notation: &str) -> Key { Key::from_str(notation).unwrap() }
fn press(editor: &mut Editor, keys: &str) { for key_name in keys.split(' ') { editor.handle_key(key(key_name)); } }
fn text(editor: &Editor) -> String { editor.buffer().contents() }

#[test]
fn mark_region_exchange_quit_and_edits_follow_emacs_marker_rules() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    for character in "one two".chars() { editor.handle_key(Key::named(KeyBase::Char(character))); }
    press(&mut editor, "C-a");
    press(&mut editor, "C-SPC");
    assert_eq!(editor.echo_message(), "Mark set");
    press(&mut editor, "C-f C-f C-f");
    assert_eq!(editor.buffer().region(), Some(((0, 0), (0, 3))));
    press(&mut editor, "C-x C-x");
    assert_eq!(editor.buffer().region(), Some(((0, 0), (0, 3))));
    assert_eq!(editor.buffer().point(), (0, 0));
    press(&mut editor, "C-g");
    assert_eq!(editor.echo_message(), "Quit");
    assert_eq!(editor.buffer().region(), None);

    press(&mut editor, "C-SPC C-f");
    editor.handle_key(key("X"));
    assert_eq!(text(&editor), "Xne two");
    assert_eq!(editor.buffer().mark(), Some((0, 0)), "a marker stays before text inserted at its position");
    assert_eq!(editor.buffer().region(), None, "modifying commands deactivate the mark");
}

#[test]
fn active_region_is_replaced_by_typing_and_deleted_by_both_delete_keys() {
    for delete_key in ["DEL", "<delete>"] {
        let mut editor = Editor::new(Buffer::new()).unwrap();
        for character in "one two three".chars() { editor.handle_key(Key::named(KeyBase::Char(character))); }
        press(&mut editor, "C-a C-f C-f C-f C-f C-SPC C-f C-f C-f");
        editor.handle_key(key(delete_key));
        assert_eq!(text(&editor), "one  three", "{delete_key}");
        assert_eq!(editor.buffer().region(), None);
    }

    let mut editor = Editor::new(Buffer::new()).unwrap();
    for character in "one two three".chars() { editor.handle_key(Key::named(KeyBase::Char(character))); }
    press(&mut editor, "C-a C-f C-f C-f C-f C-SPC C-f C-f C-f");
    editor.handle_key(key("X"));
    assert_eq!(text(&editor), "one X three");
    assert_eq!(editor.buffer().region(), None);
}
