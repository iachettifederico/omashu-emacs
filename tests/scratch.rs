use std::{fs, str::FromStr};

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::Key};
use serde_json::Value;

fn press(editor: &mut Editor, keys: &str) {
    for key in keys.split_whitespace() {
        editor.handle_key(Key::from_str(key).expect("static key"));
    }
}

fn fixture() -> Value {
    serde_json::from_str(&fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/scratch.json")).unwrap()).unwrap()
}

#[test]
fn emacs_recording_preserves_lisp_interaction_shapes() {
    let cases = fixture()["cases"].as_array().unwrap().clone();
    let case = |name: &str| cases.iter().find(|case| case["name"] == name).unwrap();

    let mut editor = Editor::new_scratch().unwrap();
    editor.erase_current_buffer().unwrap(); editor.insert_current_text("1 + 2");
    press(&mut editor, "C-j");
    assert_eq!(case("eval print last sexp")["after"], "(+ 1 2)\n3\n▮");
    assert_eq!(editor.buffer().contents(), "1 + 2\n# => 3", "C-j inserts the inspected Ruby value");

    editor.erase_current_buffer().unwrap(); editor.insert_current_text("1 + 2");
    press(&mut editor, "C-x C-e");
    assert_eq!(case("eval last sexp echoes")["after"], "(+ 1 2)▮");
    assert_eq!(editor.echo_message(), "3", "C-x C-e echoes the Ruby value");

    editor.erase_current_buffer().unwrap(); editor.insert_current_text("raise 'scratch recorded failure'");
    press(&mut editor, "C-x C-e");
    assert_eq!(case("eval error")["error"], "scratch recorded failure");
    assert!(editor.echo_message().contains("scratch recorded failure"), "Ruby errors echo their message");

    editor.erase_current_buffer().unwrap(); editor.insert_current_text("1 + 2\n3 + 4");
    editor.eval("Editor::Buffer.set_mark(0); Editor::Buffer.goto(Editor::Buffer.point_max)", "scratch-recording-shape.rb");
    press(&mut editor, "C-x C-e");
    assert_eq!(case("eval last sexp with active region")["after"], "(+ 1 2)◆\n(+ 3 4)▮");
    assert_eq!(editor.echo_message(), "7", "active regions are evaluated as Ruby");
}

#[test]
fn supplied_initial_buffer_is_untouched() {
    let mut supplied = Buffer::new();
    supplied.set_mode_name("fixture-mode");
    supplied.insert_str("supplied contents");
    let editor = Editor::new(supplied).unwrap();

    assert_eq!(editor.buffer().name(), "*scratch*");
    assert_eq!(editor.buffer().mode_name(), "fixture-mode");
    assert_eq!(editor.buffer().contents(), "supplied contents");

    let blank = Editor::new(Buffer::new()).unwrap();
    assert_eq!(blank.buffer().mode_name(), "fundamental-mode");
    assert_eq!(blank.buffer().contents(), "");
}

#[test]
fn scratch_is_ruby_and_c_x_c_w_recreates_it_with_the_recorded_welcome_shape() {
    let fixture = fixture();
    let message = fixture["initial_scratch_message"].as_str().unwrap();
    let mut editor = Editor::new_scratch().unwrap();

    assert_eq!(editor.buffer().name(), "*scratch*");
    assert_eq!(editor.buffer().mode_name(), "ruby-mode");
    assert_eq!(editor.buffer().contents(), message.replace(";;", "#").replace("Lisp evaluation", "Ruby evaluation"));

    assert!(editor.kill_current_buffer());
    press(&mut editor, "C-x C-w");
    assert_eq!(editor.buffer().name(), "*scratch*");
    assert_eq!(editor.buffer().mode_name(), "ruby-mode");
}

#[test]
fn scratch_eval_keys_echo_or_insert_inspected_values_and_recover_from_errors() {
    let mut editor = Editor::new_scratch().unwrap();
    editor.erase_current_buffer().unwrap();
    assert_eq!(editor.buffer().mode_name(), "ruby-mode");
    editor.insert_current_text("1 + 2");
    assert!(!editor.buffer().highlights(0, 1).is_empty(), "Ruby highlighting starts after the first edit");

    press(&mut editor, "C-x C-e");
    assert_eq!(editor.buffer().contents(), "1 + 2");
    assert_eq!(editor.buffer().point_char_index(), 5);
    assert_eq!(editor.echo_message(), "3");

    press(&mut editor, "C-j");
    assert_eq!(editor.buffer().contents(), "1 + 2\n# => 3");
    assert_eq!(editor.buffer().point_char_index(), 12);

    editor.erase_current_buffer().unwrap();
    editor.insert_current_text("raise 'broken'");
    press(&mut editor, "C-x C-e");
    assert_eq!(editor.buffer().contents(), "raise 'broken'");
    assert_eq!(editor.echo_message(), "RuntimeError: broken");

    editor.erase_current_buffer().unwrap();
    editor.insert_current_text("40 + 2");
    press(&mut editor, "C-x C-e");
    assert_eq!(editor.echo_message(), "42");
}

#[test]
fn scratch_region_defun_and_buffer_evaluation_apply_ruby_definitions_immediately() {
    let mut editor = Editor::new_scratch().unwrap();
    editor.erase_current_buffer().unwrap();
    assert_eq!(editor.buffer().mode_name(), "ruby-mode");
    editor.insert_current_text("1 + 2\n3 + 4");
    editor.eval("Editor::Buffer.set_mark(0); Editor::Buffer.goto(Editor::Buffer.point_max)", "scratch-test.rb");
    press(&mut editor, "C-x C-e");
    assert_eq!(editor.echo_message(), "7");

    editor.erase_current_buffer().unwrap();
    editor.insert_current_text("if true\n  Editor.command(:scratch_live) { Editor.insert('live') }\n  Editor.bind('C-c z', :scratch_live)\nend");
    editor.goto_char(0).unwrap();
    press(&mut editor, "C-M-x");
    press(&mut editor, "C-c z");
    assert!(editor.buffer().contents().starts_with("live"));

    editor.erase_current_buffer().unwrap();
    editor.insert_current_text("Editor.command(:scratch_buffer_live) { Editor.insert('buffer') }\nEditor.bind('C-c y', :scratch_buffer_live)");
    press(&mut editor, "C-c C-b");
    press(&mut editor, "C-c y");
    assert!(editor.buffer().contents().ends_with("buffer"));
}

#[test]
fn text_typed_in_scratch_survives_c_x_c_w() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("note.txt");
    fs::write(&file, "file\n").unwrap();
    let mut editor = Editor::new(Buffer::open(&file).unwrap()).unwrap();
    // Reach *scratch* through C-x b (not C-x C-w), type, then press C-x C-w.
    press(&mut editor, "C-x b");
    for character in "scratch".chars() { editor.handle_key(Key::from_str(&character.to_string()).unwrap()); }
    press(&mut editor, "RET");
    assert_eq!(editor.buffer().name(), "*scratch*");
    assert_eq!(editor.buffer().mode_name(), "ruby-mode", "the editor's own *scratch* is Ruby from the start");
    press(&mut editor, "M->");
    for character in "kept=1".chars() { editor.handle_key(Key::from_str(&character.to_string()).unwrap()); }
    press(&mut editor, "C-x C-w");
    assert!(editor.buffer().contents().ends_with("kept=1"), "C-x C-w must never replace an existing *scratch*: {:?}", editor.buffer().contents());
}
