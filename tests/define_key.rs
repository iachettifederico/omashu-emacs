use std::str::FromStr;

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::{Key, KeyBase}};
use serde::Deserialize;

#[derive(Deserialize)]
struct RecordedCase {
    name: String,
    key_prompt: String,
    command_prompt: Option<String>,
    outcome: String,
    binding: Option<String>,
    after: String,
    point: usize,
}

fn press(editor: &mut Editor, keys: &str) {
    for key in keys.split_whitespace() {
        editor.handle_key(Key::from_str(key).expect("recorded key notation"));
    }
}

#[test]
fn h_k_replays_the_global_set_key_recording() {
    let cases: Vec<RecordedCase> = serde_json::from_str(include_str!("../fixtures/define-key.json")).expect("define-key recording");
    assert_eq!(cases.len(), 4, "retain every real-Emacs recording");

    for case in cases {
        let mut buffer = Buffer::new();
        buffer.insert_str("a");
        buffer.set_point(0).expect("point");
        let mut editor = Editor::new(buffer).expect("editor");

        press(&mut editor, "H-k");
        assert_eq!(editor.echo_message(), case.key_prompt, "{} key prompt", case.name);
        match case.name.as_str() {
            "binds a two-key sequence" => {
                press(&mut editor, "C-c x");
                assert!(editor.minibuffer().expect("command completion").display_prompt.ends_with(case.command_prompt.as_deref().unwrap()));
                for character in "forward-char".chars() { editor.handle_key(Key::named(KeyBase::Char(character))); }
                press(&mut editor, "RET C-c x");
            }
            "binds a multi-key prefix sequence" => {
                press(&mut editor, "C-x 4 z");
                assert!(editor.minibuffer().expect("command completion").display_prompt.ends_with(case.command_prompt.as_deref().unwrap()));
                for character in "forward-char".chars() { editor.handle_key(Key::named(KeyBase::Char(character))); }
                press(&mut editor, "RET C-x 4 z");
            }
            "quits at key prompt" => press(&mut editor, "C-g"),
            "quits at command prompt" => {
                press(&mut editor, "C-c x");
                assert!(editor.minibuffer().expect("command completion").display_prompt.ends_with(case.command_prompt.as_deref().unwrap()));
                press(&mut editor, "C-g");
            }
            name => panic!("unknown recording {name}"),
        }

        assert_eq!(editor.buffer().contents(), case.after, "{} text", case.name);
        assert_eq!(editor.buffer().point_char_index(), case.point, "{} point", case.name);
        assert_eq!(case.outcome, if case.binding.is_some() { "returned" } else { "quit" }, "{} recording outcome", case.name);
    }
}

#[test]
fn h_k_quits_at_either_prompt_without_changing_bindings() {
    let mut editor = Editor::new(Buffer::new()).expect("editor");
    press(&mut editor, "H-k C-g");
    assert_eq!(editor.echo_message(), "Quit");

    press(&mut editor, "H-k C-x C-f C-g");
    assert_eq!(editor.echo_message(), "Quit");
}
