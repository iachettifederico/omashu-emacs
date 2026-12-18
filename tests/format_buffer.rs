use std::{fs, str::FromStr};

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::Key};
use serde::Deserialize;

const POINT: char = '▮';

#[derive(Deserialize)]
struct RecordedCase {
    name: String,
    mode: String,
    keys: String,
    before: String,
    after: String,
}

#[test]
fn format_and_reindent_replay_the_emacs_recording() {
    let cases: Vec<RecordedCase> = serde_json::from_str(&fs::read_to_string("fixtures/format-buffer.json").expect("format recording"))
        .expect("valid format recording");
    assert_eq!(cases.len(), 5, "retain every real-Emacs recording");

    for case in cases {
        let (before, point) = marker(&case.before);
        let (after, expected_point) = marker(&case.after);
        let mut buffer = Buffer::new();
        buffer.insert_str(&before);
        buffer.set_point(point).expect("recorded point");
        let mut editor = Editor::new(buffer).expect("editor");
        editor.set_current_mode_name(&case.mode);

        for notation in case.keys.split_whitespace() {
            editor.handle_key(Key::from_str(notation).expect("recorded key notation"));
        }

        assert_eq!(editor.buffer().contents(), after, "{} text", case.name);
        assert_eq!(editor.buffer().point_char_index(), expected_point, "{} point", case.name);
    }
}

#[test]
fn buffer_local_formatter_does_not_leak_to_another_buffer() {
    let mut editor = Editor::new(Buffer::new()).expect("editor");
    editor.eval_result("Editor.setq_local(:buffer_local_formatter, proc { Editor.insert(' formatted-A') })", "format-buffer-test.rb").unwrap();

    editor.select_or_create_buffer("format-buffer-B");
    editor.eval_result(r#"Editor.insert("if true  \nputs :ok\nend")"#, "format-buffer-test.rb").unwrap();
    editor.set_current_mode_name("ruby-mode");
    editor.handle_key(Key::from_str("H-=").unwrap());
    assert_eq!(editor.buffer().contents(), "if true\n  puts :ok\nend", "B falls through to reindent");

    editor.select_or_create_buffer("*scratch*");
    editor.handle_key(Key::from_str("H-=").unwrap());
    assert_eq!(editor.buffer().contents(), " formatted-A", "A retains its formatter");
}

#[test]
fn reindent_buffer_is_available_as_a_command() {
    let mut buffer = Buffer::new();
    buffer.insert_str("if true  \n\tputs :ok\nend");
    let mut editor = Editor::new(buffer).expect("editor");
    editor.set_current_mode_name("ruby-mode");
    editor.run_command_by_name("reindent-buffer").expect("reindent command");
    assert_eq!(editor.buffer().contents(), "if true\n  puts :ok\nend");
}

fn marker(source: &str) -> (String, usize) {
    let mut text = String::new();
    let mut point = None;
    for character in source.chars() {
        if character == POINT { point = Some(text.chars().count()); } else { text.push(character); }
    }
    (text, point.expect("point marker"))
}
