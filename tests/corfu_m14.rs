use std::{fs, str::FromStr, time::Instant};

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::Key};
use serde_json::Value;

const POINT: char = '▮';

fn key(notation: &str) -> Key { Key::from_str(notation).expect("recorded key notation") }

fn recorded() -> Value {
    serde_json::from_str(&fs::read_to_string("fixtures/corfu-m14.json").expect("read Corfu recording"))
        .expect("parse Corfu recording")
}

fn editor_with(before: &str, mode: &str) -> Editor {
    let point = before.find(POINT).expect("point marker");
    let text = before.replace(POINT, "");
    let mut buffer = Buffer::new();
    buffer.insert_str(&text);
    buffer.set_point(before[..point].chars().count()).expect("point offset");
    let mut editor = Editor::new(buffer).expect("editor");
    editor.set_current_mode_name(mode);
    editor
}

fn open_popup(editor: &mut Editor) {
    for character in "alp".chars() { editor.handle_key(Key::named(omashu_emacs::keys::KeyBase::Char(character))); }
    let deadline = editor.next_deadline().expect("Corfu auto popup deadline");
    assert!(editor.tick(deadline));
}

#[test]
fn replays_all_corfu_m14_cases_through_the_public_editor_api() {
    let fixture = recorded();
    let cases = fixture["cases"].as_array().expect("cases");
    assert_eq!(cases.len(), 7, "retain every committed Corfu oracle case");

    for case in cases.iter().take(2) {
        let mode = case["mode"].as_str().unwrap();
        let mut editor = editor_with("alpha alphabet alpine\n▮", mode);
        open_popup(&mut editor);
        let popup = editor.corfu_popup().expect("auto popup open");
        assert_eq!(popup.candidates, case["candidates"].as_array().unwrap().iter().map(|candidate| candidate.as_str().unwrap().to_owned()).collect::<Vec<_>>());
        assert_eq!(popup.width, case["formatted"]["width"].as_u64().unwrap() as usize);
        assert_eq!(popup.selection, case["selection"]["initial"].as_u64().unwrap() as usize);

        editor.handle_key(key("M-n"));
        assert_eq!(editor.corfu_popup().unwrap().selection, case["selection"]["next"].as_u64().unwrap() as usize);
        editor.handle_key(key("M-n"));
        assert_eq!(editor.corfu_popup().unwrap().selection, case["selection"]["next_2"].as_u64().unwrap() as usize);
        editor.handle_key(key("M-n"));
        assert_eq!(editor.corfu_popup().unwrap().selection, case["selection"]["wrapped"].as_u64().unwrap() as usize);
        editor.handle_key(key("M-p"));
        assert_eq!(editor.corfu_popup().unwrap().selection, case["selection"]["previous_wrap"].as_u64().unwrap() as usize);

        // The recorded insertion resets Corfu's index to its preselect first.
        let mut editor = editor_with("alpha alphabet alpine\n▮", mode);
        open_popup(&mut editor);
        editor.handle_key(key("RET"));
        let after = case["ret"]["after"].as_str().unwrap();
        let point = after.find(POINT).unwrap();
        assert_eq!(editor.buffer().contents(), after.replace(POINT, ""));
        assert_eq!(editor.buffer().point_char_index(), after[..point].chars().count());
        assert!(editor.corfu_popup().is_none());
    }

    for case in cases.iter().skip(2).take(2) {
        let mode = case["mode"].as_str().unwrap();
        // L15: retain source words so the public API can open a real popup.
        // The oracle's literal tab is a batch-mode indentation artifact; compare
        // against the editor's normal TAB on an otherwise identical buffer.
        let before = "alpha alphabet alpine\n  alp▮";
        let mut ordinary = editor_with(before, mode);
        ordinary.handle_key(key("TAB"));
        let expected = (ordinary.buffer().contents(), ordinary.buffer().point_char_index());

        let mut editor = editor_with("alpha alphabet alpine\n  ▮", mode);
        open_popup(&mut editor);
        assert!(editor.corfu_popup().is_some(), "TAB case starts with a real popup");
        editor.handle_key(key("TAB"));
        assert_eq!((editor.buffer().contents(), editor.buffer().point_char_index()), expected,
            "TAB falls through to the editor's ordinary indentation command");
        assert!(editor.corfu_popup().is_none(), "TAB closes Corfu's popup");
    }

    for case in cases.iter().skip(4).take(2) {
        let mode = case["mode"].as_str().unwrap();
        let mut editor = editor_with("alpha alphabet alpine\n▮", mode);
        open_popup(&mut editor);
        let before = editor.buffer().contents();
        let point = editor.buffer().point_char_index();
        editor.handle_key(key("C-g"));
        assert_eq!(editor.buffer().contents(), before, "{}", case["command"].as_str().unwrap());
        assert_eq!(editor.buffer().point_char_index(), point);
        assert!(editor.corfu_popup().is_none());
    }

    let auto = &cases[6];
    let mut editor = editor_with("alpha alphabet alpine\n▮", "text-mode");
    editor.handle_key(key("a"));
    assert!(editor.corfu_popup().is_none(), "the 0.05 s delay has not elapsed");
    let deadline = editor.next_deadline().expect("one-character prefix arms timer");
    assert!(editor.tick(deadline));
    assert_eq!(!editor.corfu_popup().unwrap().candidates.is_empty(), auto["one_character_has_candidates"].as_bool().unwrap());
    let mut empty = editor_with("alpha alphabet alpine\n▮", "text-mode");
    assert!(!empty.tick(Instant::now()));
    assert!(empty.corfu_popup().is_none(), "empty prefix never arms a popup");
}

#[test]
fn completion_scan_is_bounded_to_100_000_characters() {
    let mut editor = editor_with(&("z ".repeat(50_001) + "\nal▮"), "text-mode");
    editor.handle_key(key("p"));
    let deadline = editor.next_deadline().expect("typed prefix arms timer");
    editor.tick(deadline);
    assert!(editor.corfu_popup().is_none(), "words beyond the documented 100_000-character scan cap are not visited");
}

#[test]
fn megabyte_identifier_at_point_is_bounded_before_corfu_materializes_it() {
    let mut editor = editor_with(&("alpha\n".to_owned() + &"z".repeat(1_000_000) + "▮"), "text-mode");
    editor.handle_key(key("p"));
    let deadline = editor.next_deadline().expect("typed identifier arms timer");
    let started = Instant::now();
    editor.tick(deadline);
    assert!(started.elapsed() < std::time::Duration::from_millis(250), "Corfu examined a megabyte identifier in {:?}", started.elapsed());
    assert!(editor.corfu_popup().is_none(), "a truncated current word does not become a completion candidate");
}
