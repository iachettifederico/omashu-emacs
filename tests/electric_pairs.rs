mod support;

use std::time::{Duration, Instant};

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::{Key, KeyBase}};
use support::oracle;

const EDIT_BOUND: Duration = Duration::from_secs(2);

#[test]
fn electric_pair_recordings_match_emacs() {
    let report = oracle::replay_group("electric-pairs").expect("electric-pair fixtures load");
    assert!(report.skipped().is_empty(), "unexpected skipped recordings: {:?}", report.skipped());
    assert!(report.divergences().is_empty(), "unapproved divergences: {:?}", report.divergences());
    assert!(report.mismatches().is_empty(), "electric-pair recordings diverged:\n{}", report.mismatches().join("\n"));

    let undo = oracle::replay_group("electric-pairs-undo").expect("electric-pair undo fixtures load");
    assert!(undo.skipped().is_empty(), "unexpected skipped undo recordings: {:?}", undo.skipped());
    assert!(undo.divergences().is_empty(), "unapproved undo divergences: {:?}", undo.divergences());
    assert!(undo.mismatches().is_empty(), "electric-pair undo recordings diverged:\n{}", undo.mismatches().join("\n"));
}

#[test]
fn javascript_ts_mode_keeps_electric_quote_pairing() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let path = directory.path().join("pair.js");
    std::fs::write(&path, "").expect("write JavaScript probe");
    let mut editor = Editor::new(Buffer::open(&path).expect("open JavaScript probe")).expect("editor");

    editor.handle_key(Key::named(KeyBase::Char('\'')));

    assert_eq!(editor.buffer().mode_name(), "js-ts-mode");
    assert_eq!(editor.buffer().contents(), "''");
    assert_eq!(editor.buffer().point_char_index(), 1);
}

#[test]
fn ruby_electric_pair_balance_is_bounded_on_large_buffers() {
    let mut buffer = Buffer::new();
    buffer.set_mode_name("ruby-mode");
    buffer.insert_str(&"# comment\n".repeat(100_000));
    buffer.set_point(buffer.size()).unwrap();
    let mut editor = Editor::new(buffer).unwrap();

    let start = Instant::now();
    for _ in 0..200 { editor.handle_key(Key::named(KeyBase::Char('('))); }
    let elapsed = start.elapsed();
    assert!(elapsed < EDIT_BOUND, "200 electric-pair edits took {elapsed:?}");
}
