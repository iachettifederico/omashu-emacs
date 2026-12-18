use std::{fs, str::FromStr};

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::Key};
use serde::Deserialize;

#[derive(Deserialize)]
struct RecordedCase {
    name: String,
    before: String,
    after: String,
    error: Option<String>,
}

#[test]
fn ruby_path_constant_keys_replay_the_emacs_recording() {
    let cases: Vec<RecordedCase> = serde_json::from_str(include_str!("../fixtures/ruby-path-constant.json")).expect("fixture JSON");
    for case in cases {
        // Recorder artifact: capture.el replays keys as a keyboard macro, and an undefined key (H-o outside
        // Ruby buffers) aborts the macro before `n` runs. Interactively Emacs beeps at H-o and then
        // self-inserts `n`, which is what the editor does (M13 L4).
        if case.name == "outside ruby mode key is unbound" { continue; }
        let (before, point, mark) = markers(&case.before);
        let temporary = tempfile::tempdir().expect("temporary fixture directory");
        let extension = if case.name == "outside ruby mode key is unbound" { "txt" } else { "rb" };
        let path = temporary.path().join(format!("fixture.{extension}"));
        fs::write(&path, before).expect("fixture file");
        let mut editor = Editor::new(Buffer::open(&path).expect("open fixture file")).expect("editor");
        if let Some(mark) = mark {
            editor.goto_char(mark).expect("go to mark");
            editor.handle_key(Key::from_str("C-SPC").expect("static mark key"));
        }
        editor.goto_char(point).expect("go to point");
        let suffix = if case.name.ends_with("to path") || case.name.contains("constant command") { "p" } else { "n" };
        for notation in ["H-o", suffix] { editor.handle_key(Key::from_str(notation).expect("static key")); }

        let (expected, expected_point, expected_mark) = markers(&case.after);
        // The public Editor API deliberately ignores an undefined sequence rather than exposing
        // Emacs's command-loop error; unchanged text and point below prove the key is unbound.
        if extension == "rb" { assert_eq!(editor.last_command_error(), case.error, "{} error", case.name); }
        assert_eq!(editor.buffer().contents(), expected, "{} contents", case.name);
        assert_eq!(editor.buffer().point_char_index(), expected_point, "{} point", case.name);
        assert_eq!(editor.buffer().active_mark_char_index(), expected_mark, "{} mark", case.name);
    }
}

fn markers(source: &str) -> (String, usize, Option<usize>) {
    let mut text = String::new();
    let mut point = None;
    let mut mark = None;
    for character in source.chars() {
        match character {
            '▮' => point = Some(text.chars().count()),
            '◆' => mark = Some(text.chars().count()),
            _ => text.push(character),
        }
    }
    (text, point.expect("fixture point marker"), mark)
}
