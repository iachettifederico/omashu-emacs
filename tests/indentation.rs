use std::{fs, path::PathBuf, str::FromStr};

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::Key};
use serde_json::Value;

const POINT: char = '▮';

fn key(notation: &str) -> Key {
    Key::from_str(notation).expect("recorded key notation")
}

fn recorded() -> Value {
    serde_json::from_str(&fs::read_to_string("fixtures/indentation.json").expect("read indentation recording"))
        .expect("parse indentation recording")
}

fn setup(case: &Value) -> Editor {
    let before = case["before"].as_str().expect("recorded before state");
    let point = before.find(POINT);
    let text = before.replace(POINT, "");
    let mut buffer = Buffer::new();
    buffer.insert_str(&text);
    buffer.set_point(point.map_or_else(|| text.chars().count(), |point| text[..point].chars().count())).expect("recorded point offset");
    let mut editor = Editor::new(buffer).expect("editor");
    editor.set_current_mode_name(case["mode"].as_str().expect("recorded mode"));
    editor
}

fn assert_recorded(editor: &Editor, case: &Value) {
    let after = case["after"].as_str().expect("recorded after state");
    let point = after.find(POINT).expect("recorded point marker");
    assert_eq!(editor.buffer().contents(), after.replace(POINT, ""), "{} text", case["name"]);
    assert_eq!(editor.buffer().point_char_index(), after[..point].chars().count(), "{} point", case["name"]);
}

#[test]
fn replays_all_recorded_indentation_cases_through_keys() {
    let fixture = recorded();
    let cases = fixture["cases"].as_array().expect("recorded cases");
    assert_eq!(cases.len(), 18, "retain every real-Emacs recording");

    for case in cases {
        let mut editor = setup(case);
        match case["action"].as_str().expect("recorded action") {
            "tab" => editor.handle_key(key("TAB")),
            "return" => editor.handle_key(key("RET")),
            "indent-region" => {
                editor.handle_key(key("C-x"));
                editor.handle_key(key("h"));
                editor.handle_key(key("C-M-\\"));
            }
            action => panic!("unknown recorded action {action}"),
        }
        assert_recorded(&editor, case);
    }
}

#[test]
fn indent_region_is_available_from_m_x() {
    let fixture = recorded();
    let case = fixture["cases"].as_array().unwrap().iter().find(|case| case["name"] == "ruby indent region").unwrap();
    let mut editor = setup(case);
    editor.handle_key(key("M-x"));
    for character in "indent-region".chars() { editor.handle_key(Key::named(omashu_emacs::keys::KeyBase::Char(character))); }
    editor.handle_key(key("RET"));
    assert_recorded(&editor, case);
}

#[test]
fn literal_tabs_use_the_recorded_two_column_stops_for_vertical_motion() {
    let tab = &recorded()["literal_tab"];
    let mut buffer = Buffer::new();
    buffer.insert_str(tab["text"].as_str().unwrap());
    for (offset, field) in [(2, "after_prefix"), (3, "after_tab"), (4, "after_suffix")] {
        buffer.set_point(offset).unwrap();
        assert_eq!(buffer.current_column(), tab[field].as_u64().unwrap() as usize, "{field}");
    }
}

#[test]
fn tab_still_completes_an_m_x_minibuffer() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.handle_key(key("M-x"));
    for character in "indent-reg".chars() { editor.handle_key(Key::named(omashu_emacs::keys::KeyBase::Char(character))); }
    editor.handle_key(key("TAB"));
    assert!(editor.minibuffer().expect("completion remains active").display_prompt.ends_with("indent-region"));
}

#[test]
fn tab_still_toggles_a_magit_section() {
    let mut buffer = Buffer::new();
    buffer.set_default_directory(Some(PathBuf::from("/tmp")));
    let mut editor = Editor::new(buffer).unwrap();
    editor.run_command_by_name("magit-status").unwrap();
    let request = editor.magit_status_request_id().expect("status request");
    for (key, _) in omashu_emacs::editor::MAGIT_STATUS_READS {
        let output = match *key {
            "status" => "## main\n M tracked.txt\n",
            "subject" => "subject\n",
            "unstaged-diff" => "diff --git a/tracked.txt b/tracked.txt\n@@ -1 +1 @@\n-old\n+new\n",
            _ => "",
        };
        editor.deliver_magit_status_result(request, key, output.into());
    }
    editor.goto_magit_section("file", "tracked.txt").expect("file section");
    let before = editor.buffer().contents();
    editor.handle_key(key("TAB"));
    assert_ne!(editor.buffer().contents(), before, "Magit TAB toggles the selected section");
}
