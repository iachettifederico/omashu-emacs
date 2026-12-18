mod support;

use std::{str::FromStr, time::Instant};

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::{Key, KeyBase}};
use support::oracle;

fn press(editor: &mut Editor, keys: &str) {
    for key in keys.split_whitespace() {
        editor.handle_key(Key::from_str(key).expect("fixture key"));
    }
}

#[test]
fn multiple_cursor_recordings_match_emacs() {
    let report = oracle::replay_group("multiple-cursors").expect("multiple cursor fixtures load");
    assert!(report.skipped().is_empty(), "unexpected skips: {:?}", report.skipped());
    assert!(report.divergences().is_empty(), "unapproved divergences: {:?}", report.divergences());
    assert!(report.mismatches().is_empty(), "multiple cursor recordings diverged:\n{}", report.mismatches().join("\n"));
    assert_eq!(report.replayed_count(), 22, "every recorded case replays");
}

#[test]
fn mark_all_and_insert_undoes_the_latest_fake_cursor_edit() {
    let mut buffer = Buffer::new();
    buffer.insert_str("foo foo foo");
    buffer.set_point(0).unwrap();
    buffer.set_mark_at(3).unwrap();
    let mut editor = Editor::new(buffer).unwrap();

    press(&mut editor, "C-c a");
    editor.handle_key(Key::named(KeyBase::Char('X')));
    assert_eq!(editor.buffer().contents(), "Xfoo Xfoo Xfoo");
    press(&mut editor, "C-/");
    assert_eq!(editor.buffer().contents(), "Xfoo Xfoo foo");
}

#[test]
fn newline_discards_trailing_horizontal_whitespace() {
    let mut buffer = Buffer::new();
    buffer.insert_str("one ");
    let mut editor = Editor::new(buffer).unwrap();

    press(&mut editor, "RET");
    assert_eq!(editor.buffer().contents(), "one\n");
}

#[test]
fn mark_all_and_twenty_insertions_stay_under_two_seconds_for_one_mebibyte() {
    let mut contents = String::with_capacity(1024 * 1024);
    for _ in 0..100 {
        contents.push_str("foo");
        contents.push_str(&"x".repeat(1024 * 1024 / 100 - 3));
    }
    let mut buffer = Buffer::new();
    buffer.insert_str(&contents);
    buffer.set_point(0).unwrap();
    buffer.set_mark_at(3).unwrap();
    let mut editor = Editor::new(buffer).unwrap();

    let started = Instant::now();
    press(&mut editor, "C-c a");
    for _ in 0..20 { editor.handle_key(Key::named(KeyBase::Char('X'))); }
    let elapsed = started.elapsed();

    assert_eq!(editor.multiple_cursor_positions().len(), 99);
    assert!(elapsed.as_secs_f64() < 2.0, "mark-all plus 20 inserts took {elapsed:?}");
}
