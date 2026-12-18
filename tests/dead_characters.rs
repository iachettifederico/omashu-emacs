use std::str::FromStr;

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::Key};
use serde::Deserialize;

#[derive(Deserialize)]
struct RecordedCase {
    name: String,
    keys: String,
    after: String,
    point: usize,
    message: Option<String>,
    error: Option<String>,
}

fn press(editor: &mut Editor, keys: &str) {
    for key in keys.split_whitespace() {
        editor.handle_key(Key::from_str(key).expect("recorded key notation"));
    }
}

#[test]
fn dead_character_recordings_replay_through_the_public_editor_api() {
    let cases: Vec<RecordedCase> = serde_json::from_str(include_str!("../fixtures/dead-characters.json")).expect("dead-character recording");
    assert_eq!(cases.len(), 9, "every real-Emacs dead-character recording is replayed");

    for case in cases {
        let mut editor = Editor::new(Buffer::new()).expect("editor");
        press(&mut editor, &case.keys);
        assert_eq!(editor.buffer().contents(), case.after, "{} contents", case.name);
        assert_eq!(editor.buffer().point_char_index(), case.point, "{} point", case.name);
        // execute-kbd-macro prints an undefined continuation to batch stderr,
        // but leaves current-message nil in the JSON recording.  The public
        // editor retains its command-loop echo, so only recorded non-empty
        // messages can be compared directly.
        if let Some(message) = case.message {
            assert_eq!(editor.echo_message(), message, "{} echo message", case.name);
        }
        assert_eq!(editor.last_command_error(), case.error, "{} command error", case.name);
    }
}
