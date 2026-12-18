mod support;

use support::oracle;

#[test]
fn replays_consult_yank_pop_recordings() {
    let report = oracle::replay_group("consult").expect("consult fixtures load");
    assert_eq!(report.replayed_count(), 7, "all recorded Consult cases replay");
    assert!(report.skipped().is_empty(), "no Consult recordings are skipped: {report:#?}");
    let diverged: Vec<&str> = report.divergences().iter().map(|divergence| divergence.name.as_str()).collect();
    assert_eq!(diverged, ["consult-yank-pop selects from the kill ring without a preceding yank"], "only the approved :diverge case (navigation-m6 L9)");
    assert!(report.mismatches().is_empty(), "fixture mismatches: {report:#?}");
}

#[test]
fn consult_line_previews_the_selected_duplicate_and_quit_restores_point() {
    use omashu_emacs::{buffer::Buffer, editor::Editor, keys::Key};
    let mut buffer = Buffer::new();
    buffer.insert_str("same\nmiddle\nsame\n");
    buffer.set_point(0).unwrap();
    let mut editor = Editor::new(buffer).unwrap();
    for key in ["C-s", "C-n", "C-n"] { editor.handle_key(key.parse::<Key>().unwrap()); }
    assert_eq!(editor.buffer().point().0, 2, "second identical candidate previews line 3");
    editor.handle_key("C-g".parse().unwrap());
    assert_eq!(editor.buffer().point_char_index(), 0, "quit restores original point");
}

#[test]
fn consult_yank_pop_picker_previews_cancels_and_accepts_selection() {
    use omashu_emacs::{buffer::Buffer, editor::Editor, keys::{Key, KeyBase}};
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.kill_ring_mut().kill_new("older");
    editor.kill_ring_mut().kill_new("newer");
    editor.handle_key("M-y".parse::<Key>().unwrap());
    editor.handle_key("C-n".parse().unwrap());
    assert_eq!(editor.buffer().contents(), "older", "selection previews in the buffer");
    editor.handle_key("C-g".parse().unwrap());
    assert_eq!(editor.buffer().contents(), "", "quit removes preview");
    editor.handle_key("M-y".parse().unwrap());
    editor.handle_key("C-n".parse().unwrap());
    editor.handle_key("RET".parse().unwrap());
    assert_eq!(editor.buffer().contents(), "older", "return keeps selected preview");
    editor.handle_key(Key::named(KeyBase::Char('x')));
}

#[test]
fn history_length_alpha_sort_uses_length_then_alphabetical_without_history() {
    use omashu_emacs::completion::{Completion, DisplaySort};
    let completion = Completion::with_display_sort(
        vec!["zebra".into(), "beta".into(), "ant".into(), "able".into()],
        DisplaySort::HistoryLengthAlpha(Vec::new()),
    );
    assert_eq!(completion.matches(), ["ant", "able", "beta", "zebra"]);
}

#[test]
fn history_length_alpha_sort_keeps_recent_history_first() {
    use omashu_emacs::completion::{Completion, DisplaySort};
    let completion = Completion::with_display_sort(
        vec!["ant".into(), "beta".into(), "zebra".into(), "able".into()],
        DisplaySort::HistoryLengthAlpha(vec!["zebra".into(), "beta".into()]),
    );
    assert_eq!(completion.matches(), ["zebra", "beta", "ant", "able"]);
}
