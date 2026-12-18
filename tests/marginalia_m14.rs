use std::{fs, time::{Duration, SystemTime}};

use omashu_emacs::{
    buffer::Buffer,
    editor::Editor,
    keys::{Key, KeyBase},
    minibuffer::{compose_candidate_line, CandidateLine},
    marginalia::FaceSpan,
};
use serde_json::Value;
use tempfile::tempdir;

fn key(s: &str) -> Key { s.parse().unwrap() }
fn press(editor: &mut Editor, keys: &str) { for name in keys.split_whitespace() { editor.handle_key(key(name)); } }
fn type_text(editor: &mut Editor, text: &str) { for character in text.chars() { editor.handle_key(Key::named(KeyBase::Char(character))); } }
fn recordings() -> Value { serde_json::from_str(include_str!("../fixtures/marginalia-m14.json")).unwrap() }
fn recorded(name: &str) -> Value { recordings().as_array().unwrap().iter().find(|case| case["name"] == name).unwrap().clone() }

fn expected_spans(annotation: &Value) -> Vec<FaceSpan> {
    annotation["spans"].as_array().unwrap().iter().map(|span| FaceSpan {
        start: span["start"].as_u64().unwrap() as usize,
        end: span["end"].as_u64().unwrap() as usize,
        face: span["face"].as_str().unwrap().to_owned(),
    }).collect()
}

fn assert_annotations(editor: &Editor, lines: &[CandidateLine], snapshot: &Value) {
    for annotation in snapshot["annotations"].as_array().unwrap() {
        let candidate = annotation["candidate"].as_str().unwrap();
        let line = lines.iter().find(|line| line.text.starts_with(candidate)).unwrap_or_else(|| panic!("missing candidate {candidate:?} in {lines:#?}"));
        assert_eq!(line.text, candidate, "{candidate}: annotations never change the completion candidate");
        let display = line.annotation.as_ref().unwrap_or_else(|| panic!("missing annotation for {candidate:?}"));
        assert_eq!(display.text, annotation["text"].as_str().unwrap(), "{candidate}: recorded annotation text");
        assert_eq!(display.column, Some(annotation["column"].as_u64().unwrap() as usize), "{candidate}: recorded annotation column");
        assert_eq!(display.spans, expected_spans(annotation), "{candidate}: recorded annotation faces");
        assert_eq!(compose_candidate_line(line), format!("{}{}{}", candidate, " ".repeat(display.column.unwrap().saturating_sub(candidate.chars().count())), display.text), "{candidate}: recorded composed display line");
        assert_eq!(editor.minibuffer_candidate_face_spans(candidate), expected_spans(annotation), "{candidate}: editor exposes recorded annotation faces");
    }
}

#[test]
fn replays_command_docstring_and_binding_annotations() {
    let snapshot = &recorded("M-x commands show docstrings and bindings")["snapshots"][0];
    let mut editor = Editor::new(Buffer::new()).unwrap();
    press(&mut editor, "M-x");
    type_text(&mut editor, snapshot["contents"].as_str().unwrap());
    let view = editor.minibuffer().unwrap();
    assert_annotations(&editor, &view.candidates, snapshot);
}

#[test]
fn replays_file_modes_sizes_and_dates_annotations() {
    let snapshot = &recorded("find-file shows file modes size and modification time")["snapshots"][0];
    let root = tempdir().unwrap();
    let directory = root.path().join(".cache/marginalia-m14");
    fs::create_dir_all(&directory).unwrap();
    let file = directory.join("annotated.txt");
    fs::write(&file, "annotation\n").unwrap();
    fs::File::open(&file).unwrap().set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1_577_923_200)).unwrap();
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.prompt_find_file(directory);
    let view = editor.minibuffer().unwrap();
    assert_annotations(&editor, &view.candidates, snapshot);
}

#[test]
fn replays_consult_buffer_size_mode_and_path_annotations() {
    let snapshot = &recorded("consult-buffer shows buffer size mode and file path")["snapshots"][0];
    let root = tempdir().unwrap();
    let directory = root.path().join(".cache/marginalia-m14");
    fs::create_dir_all(&directory).unwrap();
    let file = directory.join("buffer.rb");
    fs::write(&file, "puts :marginalia_m14   \n").unwrap();

    let mut scratch = Buffer::new();
    scratch.set_mode_name("lisp-interaction-mode");
    let mut editor = Editor::new(scratch).unwrap();
    editor.get_or_create_buffer("m14 plain");
    editor.select_or_create_buffer("m14 plain");
    type_text(&mut editor, "plain");
    press(&mut editor, "RET");
    editor.get_or_create_buffer("*Messages*");
    editor.select_or_create_buffer("*Messages*");
    type_text(&mut editor, &"m".repeat(480));
    editor.find_file(&file).unwrap();
    press(&mut editor, "C-x b");
    let view = editor.minibuffer().unwrap();
    assert_annotations(&editor, &view.candidates, snapshot);
}
