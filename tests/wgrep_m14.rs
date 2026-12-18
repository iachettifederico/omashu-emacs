use std::{fs, time::{Duration, Instant}};

use my_emacs::{buffer::Buffer, editor::Editor, keys::{Key, KeyBase}};
use serde_json::Value;
use tempfile::tempdir;

fn press(editor: &mut Editor, keys: &str) {
    for key in keys.split_whitespace() { editor.handle_key(key.parse::<Key>().unwrap()); }
}

fn type_text(editor: &mut Editor, text: &str) {
    for character in text.chars() { editor.handle_key(Key::named(KeyBase::Char(character))); }
}

fn case(name: &str) -> Value {
    serde_json::from_str::<Vec<Value>>(include_str!("../fixtures/wgrep-m14.json")).unwrap()
        .into_iter().find(|case| case["name"] == name).unwrap()
}

fn export() -> (Editor, tempfile::TempDir) {
    let root = tempdir().unwrap();
    fs::create_dir(root.path().join(".git")).unwrap();
    fs::write(root.path().join("alpha.txt"), "alpha needle\nalpha spare\n").unwrap();
    fs::write(root.path().join("beta.txt"), "beta needle\nbeta spare\n").unwrap();
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.set_current_default_directory(root.path().to_path_buf());
    press(&mut editor, "C-c r"); type_text(&mut editor, "needle");
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        editor.poll_processes();
        if editor.minibuffer().is_some_and(|view| view.candidates.len() == 2) { break; }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(editor.minibuffer().unwrap().candidates.len(), 2, "ripgrep completed");
    press(&mut editor, "C-. E");
    (editor, root)
}

fn enter_wgrep(editor: &mut Editor) { press(editor, "C-c C-e"); }

fn first_result(editor: &mut Editor) { press(editor, "C-< C-n C-n C-a"); }
fn second_result(editor: &mut Editor) { press(editor, "C-< C-n C-n C-n C-a"); }

fn replace_result(editor: &mut Editor, result: usize, old: &str, new: &str) {
    if result == 0 { first_result(editor); } else { second_result(editor); }
    press(editor, "C-e");
    for _ in 0..old.chars().count() { press(editor, "DEL"); }
    type_text(editor, new);
}

#[test]
fn replays_enter_edit_mode_and_read_only_prefix() {
    let recorded = case("editability");
    let (mut editor, _root) = export();
    enter_wgrep(&mut editor);
    assert_eq!(editor.buffer().mode_name(), recorded["snapshots"][1]["buffer"]["mode"].as_str().unwrap());
    assert_eq!(editor.echo_message(), recorded["snapshots"][1]["messages"][0].as_str().unwrap());
    first_result(&mut editor); press(&mut editor, "C-f"); type_text(&mut editor, "x");
    assert_eq!(editor.echo_message(), recorded["snapshots"][1]["editability"]["prefix"]["insert_error"].as_str().unwrap());
    assert!(editor.buffer().contents().contains("alpha.txt:1:alpha needle"));
}

#[test]
fn replays_finish_and_auto_saves_all_changed_files() {
    let recorded = case("finish");
    let (mut editor, root) = export();
    enter_wgrep(&mut editor);
    replace_result(&mut editor, 0, "alpha needle", "alpha changed");
    replace_result(&mut editor, 1, "beta needle", "beta changed");
    press(&mut editor, "C-c C-c");
    assert_eq!(editor.echo_message(), recorded["snapshots"][1]["messages"].as_array().unwrap().last().unwrap().as_str().unwrap());
    assert_eq!(editor.buffer().mode_name(), recorded["snapshots"][1]["buffer"]["mode"].as_str().unwrap());
    assert_eq!(fs::read_to_string(root.path().join("alpha.txt")).unwrap(), "alpha changed\nalpha spare\n");
    assert_eq!(fs::read_to_string(root.path().join("beta.txt")).unwrap(), "beta changed\nbeta spare\n");
}

#[test]
fn replays_abort_restoring_export_without_writing_files() {
    let recorded = case("abort");
    let (mut editor, root) = export();
    let before = editor.buffer().contents();
    enter_wgrep(&mut editor);
    replace_result(&mut editor, 0, "alpha needle", "alpha changed");
    press(&mut editor, "C-c C-k");
    assert_eq!(editor.echo_message(), recorded["snapshots"][1]["messages"][0].as_str().unwrap());
    assert_eq!(editor.buffer().contents(), before);
    assert_eq!(fs::read_to_string(root.path().join("alpha.txt")).unwrap(), "alpha needle\nalpha spare\n");
}

#[test]
fn replays_mark_deletion_and_finish() {
    let recorded = case("deletion");
    let (mut editor, root) = export();
    enter_wgrep(&mut editor);
    first_result(&mut editor); press(&mut editor, "C-c C-d C-c C-c");
    assert_eq!(editor.echo_message(), recorded["snapshots"][2]["messages"].as_array().unwrap().last().unwrap().as_str().unwrap());
    assert_eq!(fs::read_to_string(root.path().join("alpha.txt")).unwrap(), "alpha spare\n");
    assert_eq!(fs::read_to_string(root.path().join("beta.txt")).unwrap(), "beta needle\nbeta spare\n");
}

#[test]
fn rejects_a_line_changed_on_disk_since_export() {
    let (mut editor, root) = export();
    enter_wgrep(&mut editor);
    replace_result(&mut editor, 0, "alpha needle", "alpha changed");
    fs::write(root.path().join("alpha.txt"), "disk changed\nalpha spare\n").unwrap();
    press(&mut editor, "C-c C-c");
    assert_eq!(editor.echo_message(), "There is an unapplied change. (0 changed)");
    assert_eq!(fs::read_to_string(root.path().join("alpha.txt")).unwrap(), "disk changed\nalpha spare\n");
}
