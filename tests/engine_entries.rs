use std::{fs, str::FromStr};

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::{Key, KeyBase}};
use serde::Deserialize;
use tempfile::tempdir;

#[derive(Deserialize)]
struct RecordedCase {
    name: String,
    expression: String,
    echo: String,
    error: Option<String>,
    after: String,
    point: usize,
}

fn press(editor: &mut Editor, keys: &str) {
    for key in keys.split_whitespace() {
        editor.handle_key(Key::from_str(key).expect("recorded key notation"));
    }
}

fn type_text(editor: &mut Editor, text: &str) {
    for character in text.chars() { editor.handle_key(Key::named(KeyBase::Char(character))); }
}

#[test]
fn meta_colon_evaluates_ruby_with_the_recorded_emacs_inspect_shapes() {
    let cases: Vec<RecordedCase> = serde_json::from_str(include_str!("../fixtures/engine-entries.json")).expect("engine entry recording");
    assert_eq!(cases.len(), 4, "retain every real-Emacs recording");

    // Real Emacs's eval-expression prints 3, "hello", and nil.  Ruby's matching
    // inspected expressions are 1 + 2, "hello", and nil respectively.
    for case in cases {
        let mut buffer = Buffer::new();
        buffer.insert_str("unchanged");
        buffer.set_point(0).expect("point");
        let mut editor = Editor::new(buffer).expect("editor");
        press(&mut editor, "M-:");
        assert_eq!(editor.minibuffer().expect("Eval minibuffer").display_prompt, "Eval: ", "{} prompt", case.name);
        let expression = match case.name.as_str() {
            "integer result" => "1 + 2",
            "string result" => "\"hello\"",
            "nil result" => "nil",
            "evaluation error" => "raise 'recorded failure'",
            name => panic!("unknown recording {name}"),
        };
        type_text(&mut editor, expression);
        press(&mut editor, "RET");

        assert_eq!(editor.buffer().contents(), case.after, "{} leaves the buffer unchanged", case.name);
        assert_eq!(editor.buffer().point_char_index(), case.point, "{} leaves point unchanged", case.name);
        match case.error {
            None => assert_eq!(editor.echo_message(), case.echo, "{} inspect result", case.name),
            Some(error) => {
                assert!(editor.echo_message().contains(&error), "{}", editor.echo_message());
                type_text(&mut editor, "x");
                assert_eq!(editor.buffer().contents(), "xunchanged", "{} leaves the editor usable", case.name);
            }
        }
        assert!(!case.expression.is_empty());
    }
}

#[test]
fn reload_config_rereads_xdg_init_without_duplicate_bindings_or_hooks() {
    let config_home = tempdir().expect("temporary XDG config home");
    let init = config_home.path().join("omashu-emacs/init.rb");
    fs::create_dir_all(init.parent().unwrap()).unwrap();
    fs::write(&init, "Editor.command(:reload_probe) { Editor.insert('once') }\nEditor.bind('C-c r', :reload_probe)\n").unwrap();
    // SAFETY: this dedicated test binary has no other test that reads XDG_CONFIG_HOME.
    unsafe { std::env::set_var("XDG_CONFIG_HOME", config_home.path()); }

    let mut editor = Editor::new(Buffer::new()).expect("editor");
    editor.run_command_by_name("reload_config").expect("first reload");
    assert_eq!(editor.echo_message(), format!("Reloaded {}", init.display()));
    editor.run_command_by_name("reload_config").expect("second reload");
    press(&mut editor, "C-c r");
    assert_eq!(editor.buffer().contents(), "once", "reloading replaces instead of stacking the binding");

    fs::write(&init, "raise 'reload recorded failure'\n").unwrap();
    let error = editor.run_command_by_name("reload_config").expect_err("reload error");
    assert!(error.contains("reload recorded failure"), "{error}");
    type_text(&mut editor, "x");
    assert_eq!(editor.buffer().contents(), "oncex", "a failed reload leaves the editor usable");
}
