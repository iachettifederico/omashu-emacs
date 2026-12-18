use std::{fs, path::Path, str::FromStr, time::{Duration, Instant}};

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::Key};
use serde_json::Value;

fn create_editor(path: &Path) -> Editor { Editor::new(Buffer::open(path).unwrap()).unwrap() }
fn press(editor: &mut Editor, key: &str) { editor.handle_key(Key::from_str(key).unwrap()); }
fn recordings() -> Vec<Value> { serde_json::from_str(include_str!("../fixtures/auto-revert.json")).unwrap() }
fn revert_point_recordings() -> Vec<Value> { serde_json::from_str(include_str!("../fixtures/revert-point.json")).unwrap() }
fn result(case: &Value) -> &Value { &case["result"] }
fn expected_bool(value: &Value) -> bool { value.as_bool().unwrap_or(false) }
fn messages(case: &Value) -> String { case["messages"].as_array().unwrap().iter().map(|message| message.as_str().unwrap()).collect::<String>() }

fn assert_state(editor: &Editor, expected: &Value, root: &Path) {
    let buffer = editor.buffer();
    assert_eq!(buffer.contents(), expected["contents"].as_str().unwrap());
    assert_eq!(buffer.point_char_index(), expected["point"].as_u64().unwrap() as usize - 1);
    assert_eq!(buffer.mark_char_index(), expected["mark"].as_u64().map(|mark| mark as usize - 1));
    assert_eq!(buffer.region_active(), expected_bool(&expected["mark_active"]));
    assert_eq!(buffer.is_modified(), expected_bool(&expected["modified"]));
    assert_eq!(buffer.file_path().is_some_and(Path::exists), expected_bool(&expected["visited_file_exists"]));
    drop(buffer);
    assert_eq!(editor.window_layout(80, 24).into_iter().find(|window| window.selected).unwrap().top_line, expected["window_start"].as_u64().unwrap() as usize - 1);
    let _ = root;
}

#[test]
fn replays_every_auto_revert_recording_through_public_editor_api() {
    let cases = recordings();
    assert_eq!(cases.len(), 5);
    let root = tempfile::tempdir().unwrap();
    let now = Instant::now() + Duration::from_secs(1);

    let unmodified = &cases[0];
    let file = root.path().join("unmodified.txt");
    fs::write(&file, "one\ntwo\nthree\n").unwrap();
    let mut editor = create_editor(&file);
    editor.goto_char(1).unwrap(); press(&mut editor, "C-SPC"); press(&mut editor, "C-g"); editor.goto_char(5).unwrap();
    fs::write(&file, "ONE\ntwo\nthree\nfour\n").unwrap();
    assert!(editor.tick(now + Duration::from_secs(5)));
    assert_eq!(editor.echo_message(), unmodified["messages"][0].as_str().unwrap());
    assert_state(&editor, result(unmodified), root.path());

    let modified = &cases[1];
    let file = root.path().join("modified.txt");
    fs::write(&file, "one\ntwo\n").unwrap();
    let mut editor = create_editor(&file);
    editor.goto_char(1).unwrap(); press(&mut editor, "X");
    fs::write(&file, "ONE\ntwo\n").unwrap();
    assert!(!editor.tick(now + Duration::from_secs(5)));
    assert_eq!(editor.echo_message(), messages(modified));
    assert_state(&editor, result(modified), root.path());

    let deleted = &cases[2];
    let file = root.path().join("deleted.txt");
    fs::write(&file, "one\n").unwrap();
    let mut editor = create_editor(&file);
    fs::remove_file(&file).unwrap();
    assert!(!editor.tick(now + Duration::from_secs(5)));
    assert_eq!(editor.echo_message(), messages(deleted));
    assert_state(&editor, result(deleted), root.path());

    let f5_unmodified = &cases[3];
    let file = root.path().join("f5-unmodified.txt");
    fs::write(&file, "one\ntwo\n").unwrap();
    let mut editor = create_editor(&file);
    editor.goto_char(4).unwrap(); fs::write(&file, "ONE\ntwo\n").unwrap();
    press(&mut editor, "<f5>");
    let answer = &result(f5_unmodified)["answers"][0];
    assert_eq!(editor.minibuffer().unwrap().display_prompt, format!("{} (y or n) ", answer["prompt"].as_str().unwrap().replace("<ROOT>", &root.path().display().to_string())));
    press(&mut editor, if answer["answer"].as_bool().unwrap() { "y" } else { "n" });
    assert_eq!(editor.echo_message(), messages(f5_unmodified));
    assert_state(&editor, &result(f5_unmodified)["state"], root.path());

    let f5_modified = &cases[4];
    let file = root.path().join("f5-modified.txt");
    fs::write(&file, "one\ntwo\n").unwrap();
    let mut editor = create_editor(&file);
    editor.goto_char(1).unwrap(); press(&mut editor, "X"); fs::write(&file, "ONE\ntwo\n").unwrap();
    for answer in result(f5_modified)["answers"].as_array().unwrap() {
        press(&mut editor, "<f5>");
        assert_eq!(editor.minibuffer().unwrap().display_prompt, format!("{} (y or n) ", answer["prompt"].as_str().unwrap().replace("<ROOT>", &root.path().display().to_string())));
        press(&mut editor, if answer["answer"].as_bool().unwrap_or(false) { "y" } else { "n" });
    }
    assert_eq!(editor.echo_message(), messages(f5_modified));
    assert_state(&editor, &result(f5_modified)["state"], root.path());
}

#[test]
fn auto_revert_deadline_only_exists_while_a_file_buffer_is_open() {
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("note.txt");
    fs::write(&file, "one\n").unwrap();
    let mut editor = Editor::new(Buffer::new()).unwrap();
    assert!(editor.next_deadline().is_none(), "non-file editors stay idle");
    editor.find_file(&file).unwrap();
    assert!(editor.next_deadline().is_some(), "opening a file starts auto-revert polling");
    assert!(editor.kill_current_buffer(), "the file buffer is killed");
    assert!(editor.next_deadline().is_none(), "killing the last file buffer stops polling");
}

fn set_recorded_position_and_mark(editor: &mut Editor, old: &Value) {
    if let Some(mark) = old["mark"].as_u64() {
        editor.goto_char(mark as usize - 1).unwrap();
        press(editor, "C-SPC");
        if !expected_bool(&old["mark_active"]) { press(editor, "C-g"); }
    }
    editor.goto_char(old["point"].as_u64().unwrap() as usize - 1).unwrap();
}

fn assert_recorded_revert_state(editor: &Editor, expected: &Value) {
    assert_eq!(editor.buffer().contents(), expected["text"].as_str().unwrap());
    assert_eq!(editor.buffer().point_char_index(), expected["point"].as_u64().unwrap() as usize - 1);
    assert_eq!(editor.buffer().mark_char_index(), expected["mark"].as_u64().map(|mark| mark as usize - 1));
    assert_eq!(editor.buffer().region_active(), expected_bool(&expected["mark_active"]));
}

#[test]
fn replays_every_revert_point_recording_via_poll_and_f5() {
    let cases = revert_point_recordings();
    assert_eq!(cases.len(), 26);
    let root = tempfile::tempdir().unwrap();
    let now = Instant::now() + Duration::from_secs(1);

    for case in &cases {
        let file = root.path().join(format!("poll-{}.txt", case["name"].as_str().unwrap()));
        fs::write(&file, case["old_text"].as_str().unwrap()).unwrap();
        let mut editor = create_editor(&file);
        set_recorded_position_and_mark(&mut editor, &case["old"]);
        fs::write(&file, case["new_text"].as_str().unwrap()).unwrap();
        editor.tick(now + Duration::from_secs(5));
        assert_recorded_revert_state(&editor, &case["revert"]);

        let file = root.path().join(format!("f5-{}.txt", case["name"].as_str().unwrap()));
        fs::write(&file, case["old_text"].as_str().unwrap()).unwrap();
        let mut editor = create_editor(&file);
        set_recorded_position_and_mark(&mut editor, &case["old"]);
        fs::write(&file, case["new_text"].as_str().unwrap()).unwrap();
        press(&mut editor, "<f5>");
        press(&mut editor, "y");
        assert_recorded_revert_state(&editor, &case["revert"]);
    }
}
