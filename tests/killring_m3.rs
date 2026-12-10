use std::str::FromStr;

use my_emacs::{buffer::Buffer, editor::Editor, keys::{Key, KeyBase}};

fn key(notation: &str) -> Key { Key::from_str(notation).unwrap() }
fn press(editor: &mut Editor, keys: &str) { for key_name in keys.split(' ') { editor.handle_key(key(key_name)); } }
fn type_text(editor: &mut Editor, text: &str) { for character in text.chars() { editor.handle_key(Key::named(if character == '\n' { KeyBase::Return } else { KeyBase::Char(character) })); } }
fn text(editor: &Editor) -> String { editor.buffer().contents() }
fn editor_at(before: &str, point: usize, mark: Option<usize>) -> Editor {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    type_text(&mut editor, before);
    press(&mut editor, "C-a");
    for _ in 0..before.matches('\n').count() { press(&mut editor, "C-p"); }
    press(&mut editor, "C-a");
    if let Some(mark) = mark {
        for _ in 0..mark { press(&mut editor, "C-f"); }
        press(&mut editor, "C-SPC");
    }
    let current = mark.unwrap_or(0);
    for _ in current..point { press(&mut editor, "C-f"); }
    editor
}

#[test]
fn replays_kill_and_delete_selection_recordings() {
    let mut editor = editor_at("one two three", 7, Some(4));
    press(&mut editor, "C-w");
    assert_eq!(text(&editor), "one  three");
    assert_eq!(editor.kill_ring().latest(), Some("two"));
    assert_eq!(editor.buffer().point(), (0, 4));

    let mut editor = editor_at("one two three", 7, Some(4));
    press(&mut editor, "M-w");
    assert_eq!(text(&editor), "one two three");
    assert_eq!(editor.kill_ring().latest(), Some("two"));
    assert_eq!(editor.buffer().region(), None);

    for (before, point, after, killed) in [
        ("one\ntwo\nthree", 6, "one\ntw\nthree", "o"),
        ("one\ntwo", 3, "onetwo", "\n"),
        ("one\n\ntwo", 4, "one\ntwo", "\n"),
    ] {
        let mut editor = editor_at(before, point, None);
        press(&mut editor, "C-k");
        assert_eq!(text(&editor), after);
        assert_eq!(editor.kill_ring().latest(), Some(killed));
    }

    let mut editor = editor_at("one\nlast", 8, None);
    press(&mut editor, "C-k");
    assert_eq!(text(&editor), "one\nlast");
    assert_eq!(editor.echo_message(), "End of buffer");
    assert_eq!(editor.kill_ring().latest(), None);
}

#[test]
fn yank_marks_its_start_and_consecutive_kills_append() {
    let mut editor = editor_at("one\ntwo\nthree", 3, None);
    press(&mut editor, "C-k C-k");
    assert_eq!(text(&editor), "one\nthree");
    assert_eq!(editor.kill_ring().latest(), Some("\ntwo"));

    let mut editor = editor_at("one\ntwo", 4, None);
    editor.kill_ring_mut().kill_new("inserted");
    press(&mut editor, "C-y");
    assert_eq!(text(&editor), "one\ninsertedtwo");
    assert_eq!(editor.buffer().point(), (1, 8));
    assert_eq!(editor.buffer().mark(), Some((1, 0)));
    assert_eq!(editor.echo_message(), "Mark set");
}

#[test]
fn hyper_minus_kills_the_whole_line() {
    let mut editor = editor_at("one\ntwo\nthree", 5, None);
    press(&mut editor, "H--");
    assert_eq!(text(&editor), "one\nthree");
    assert_eq!(editor.kill_ring().latest(), Some("two\n"));
}
