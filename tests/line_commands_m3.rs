mod support;

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::Key};
use support::oracle;

#[test]
fn replays_every_line_command_recording_and_checks_approved_divergences() {
    let report = oracle::replay_group("line-commands").expect("line-command fixtures load");
    assert_eq!(report.replayed_count(), 31, "every fixture action is replayed");
    let allowed_skips: Vec<String> = vec![];
    assert_eq!(report.skipped(), allowed_skips, "new unreproducible setup must be allow-listed");
    assert_eq!(report.divergences().len(), 2, "only the two S5-approved fixes diverge");

    let divergences = report.divergences();
    assert_eq!(divergences[0].name, "move last line without trailing newline down quirk");
    assert_eq!(divergences[0].after, "one\nthree\ntw▮o");
    assert_eq!(divergences[0].kill, None);
    assert_eq!(divergences[0].error, None);
    assert_eq!(divergences[1].name, "move region onto last line without trailing newline divergence");
    assert_eq!(divergences[1].after, "one\nfour\n◆two\nthree▮");
    assert_eq!(divergences[1].kill, None);
    assert_eq!(divergences[1].error, None);
    assert!(report.mismatches().is_empty(), "fixture mismatches: {report:#?}");
}

#[test]
fn duplicate_line_is_one_undo_group_and_keeps_kill_ring_empty() {
    let mut buffer = Buffer::new();
    buffer.insert_str("one\ntwo\nthree");
    buffer.set_point(5).unwrap();
    let mut editor = Editor::new(buffer).unwrap();

    editor.handle_key("H-d".parse::<Key>().unwrap());
    assert_eq!(editor.buffer().contents(), "one\ntwo\ntwo\nthree");
    assert_eq!(editor.buffer().point_char_index(), 9);
    assert_eq!(editor.kill_ring().latest(), None);

    editor.handle_key("C-/".parse::<Key>().unwrap());
    assert_eq!(editor.buffer().contents(), "one\ntwo\nthree");
    assert_eq!(editor.buffer().point_char_index(), 5);
}
