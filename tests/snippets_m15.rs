//! S5 replay: snippets are loaded only from fixture directories, never the user's home.
use std::{fs, path::Path};
use omashu_emacs::{buffer::Buffer, editor::Editor, keys::Key, theme::Theme};
use tempfile::tempdir;

fn press(editor: &mut Editor, keys: &str) { for key in keys.split_whitespace() { editor.handle_key(key.parse::<Key>().unwrap()); } }
fn write(path: &Path, text: &str) { fs::create_dir_all(path.parent().unwrap()).unwrap(); fs::write(path, text).unwrap(); }
fn state(editor: &Editor, text: &str, point: usize, field: Option<usize>, active: bool) { assert_eq!(editor.buffer().contents(), text); assert_eq!(editor.buffer().point_char_index(), point); assert_eq!(editor.snippet_active_field(), field); assert_eq!(editor.snippet_active(), active); }
fn setup() -> (tempfile::TempDir, Editor) {
    let temp = tempdir().unwrap(); let snippets = temp.path().join("snippets");
    write(&snippets.join("ruby-ts-mode/01-do.yasnippet"), "# key: do\n# name: do\n# --\ndo |${1:v}|\n  $0\n  end");
    write(&snippets.join("ruby-ts-mode/02-def.yasnippet"), "# key: def\n# name: def\n# --\ndef ${1:method_name}\n  $0\nend");
    write(&snippets.join("ruby-ts-mode/03-class-test.yasnippet"), "# key: ct\n# name: class test\n# --\nclass `(jeg2/camelize (buffer-name (current-buffer)))` < MiniTest::Unit::TestCase\n  $0\nend");
    write(&snippets.join("ruby-ts-mode/.yas-parents"), "fundamental-mode\n");
    write(&snippets.join("text-mode/.yas-parents"), "fundamental-mode\n");
    write(&snippets.join("fundamental-mode/01-lorem.yasnippet"), &format!("# key: lorem\n# name: Lorem ipsum\n# --\n{}", "x".repeat(446)));
    write(&snippets.join("fundamental-mode/02-shebang.yasnippet"), "# key: shebang\n# name: Shebang Line\n# --\n#!${1:`(yas/choose-value '(\"/usr/bin/env ruby\" \"/bin/bash\" \"/bin/sh\"))`}\n$0");
    write(&snippets.join("fundamental-mode/03-cf.yasnippet"), "# key: cf\n# name: Camel Case File Name\n# --\n`(capitalize (file-name-nondirectory (file-name-sans-extension (buffer-file-name))))`");
    let mut editor = Editor::new(Buffer::new()).unwrap(); editor.set_current_mode_name("ruby-ts-mode");
    editor.eval_result(&format!("Editor.set_default(:snippets_config_dir, {:?}); Editor.set_default(:snippets_fallback_dir, {:?})", snippets.display().to_string(), temp.path().join("none").display().to_string()), "snippets-test.rb").unwrap();
    (temp, editor)
}

#[test] fn replay_expansion_and_each_field_edit() {
    let (_temp, mut editor) = setup(); editor.insert_current_text("def"); press(&mut editor, "<backtab>"); state(&editor, "def method_name\n  \nend", 4, Some(1), true);
    for (key, text, point) in [("g", "def g\n  \nend", 5), ("r", "def gr\n  \nend", 6), ("e", "def gre\n  \nend", 7), ("e", "def gree\n  \nend", 8), ("t", "def greet\n  \nend", 9)] { press(&mut editor, key); state(&editor, text, point, Some(1), true); }
}

#[test] fn replay_mirrors_after_each_typed_character_and_next_field() {
    let (_temp, mut editor) = setup(); editor.insert_current_text("do"); press(&mut editor, "<backtab>"); state(&editor, "do |v|\n  \n  end", 4, Some(1), true);
    for (key, text, point) in [("a", "do |a|\n  \n  end", 5), ("b", "do |ab|\n  \n  end", 6), ("c", "do |abc|\n  \n  end", 7)] { press(&mut editor, key); state(&editor, text, point, Some(1), true); }
    press(&mut editor, "TAB"); state(&editor, "do |abc|\n  \n  end", 11, None, false);
}

#[test] fn replay_exit_and_tab_after_exit() {
    let (_temp, mut editor) = setup(); editor.insert_current_text("def"); press(&mut editor, "<backtab> g r e e t TAB"); state(&editor, "def greet\n  \nend", 12, None, false);
    press(&mut editor, "TAB"); state(&editor, "def greet\n    \nend", 14, None, false);
}

#[test] fn replay_insert_snippet_prompt_and_candidates() {
    let (_temp, mut editor) = setup(); press(&mut editor, "C-<tab>"); let view = editor.minibuffer().unwrap();
    assert!(view.display_prompt.ends_with("Choose a snippet: "));
    assert_eq!(view.candidates.into_iter().map(|candidate| candidate.text).collect::<Vec<_>>(), ["do", "def", "class test", "Lorem ipsum", "Shebang Line", "Camel Case File Name"]);
}

#[test]
fn active_field_face_covers_the_active_field_and_moves_on_tab() {
    let (temp, mut editor) = setup();
    assert_eq!(Theme::load().face("yas-field-highlight-face"), Theme::load().face("region"));
    write(&temp.path().join("snippets/ruby-ts-mode/04-pair.yasnippet"), "# key: pair\n# name: pair\n# --\n${1:left} ${2:right} $0");
    editor.insert_current_text("pair");
    press(&mut editor, "<backtab>");
    let inputs = editor.render_window_inputs(80, 10);
    assert_eq!(inputs[0].face_runs.iter().filter(|face| face.face == "yas-field-highlight-face").map(|face| (face.line, face.start, face.end)).collect::<Vec<_>>(), [(0, 0, 4)]);
    press(&mut editor, "TAB");
    let inputs = editor.render_window_inputs(80, 10);
    assert_eq!(inputs[0].face_runs.iter().filter(|face| face.face == "yas-field-highlight-face").map(|face| (face.line, face.start, face.end)).collect::<Vec<_>>(), [(0, 5, 10)]);
}

#[test] fn replay_no_snippet_message() { let (_temp, mut editor) = setup(); editor.insert_current_text("none"); press(&mut editor, "<backtab>"); assert_eq!(editor.buffer().contents(), "none"); assert_eq!(editor.echo_message(), ""); }

#[test] fn replay_parent_modes() {
    let (_temp, mut editor) = setup(); editor.insert_current_text("lorem"); press(&mut editor, "<backtab>"); assert_eq!(editor.buffer().contents().chars().count(), 446);
    editor.erase_current_buffer().unwrap(); editor.set_current_mode_name("text-mode"); editor.insert_current_text("lorem"); press(&mut editor, "<backtab>"); assert_eq!(editor.buffer().contents().chars().count(), 446);
}

#[test] fn replay_file_name_expression() {
    let (temp, mut editor) = setup(); let file = temp.path().join("app/models/user_profile.rb"); write(&file, ""); editor.find_file(&file).unwrap(); editor.set_current_mode_name("ruby-ts-mode"); editor.insert_current_text("cf"); press(&mut editor, "<backtab>"); assert_eq!(editor.buffer().contents(), "UserProfile");
}

#[test] fn replay_jeg2_camelize_void_text() { let (_temp, mut editor) = setup(); editor.insert_current_text("ct"); press(&mut editor, "<backtab>"); assert_eq!(editor.buffer().contents(), "class Symbol’s function definition is void: jeg2/camelize < MiniTest::Unit::TestCase\n  \nend"); }

#[test]
fn replay_yas_choose_value() {
    let (_temp, mut editor) = setup();
    editor.set_current_mode_name("fundamental-mode");
    editor.insert_current_text("shebang");
    press(&mut editor, "<backtab>");
    let view = editor.minibuffer().expect("choose-value opens completion");
    assert!(view.display_prompt.ends_with("Choose: "));
    assert_eq!(view.candidates.into_iter().map(|candidate| candidate.text).collect::<Vec<_>>(), serde_json::from_str::<serde_json::Value>(include_str!("../fixtures/snippets-m15-vertico.json")).unwrap()[0]["snapshots"][0]["candidates"].as_array().unwrap().iter().map(|candidate| candidate.as_str().unwrap().to_owned()).collect::<Vec<_>>());
    press(&mut editor, "C-n RET");
    assert_eq!(editor.buffer().contents(), "#!/bin/bash\n");
    assert_eq!(editor.snippet_active_field(), Some(1));

    let (_temp, mut cancelled) = setup();
    cancelled.set_current_mode_name("fundamental-mode");
    cancelled.insert_current_text("shebang");
    press(&mut cancelled, "<backtab> C-g");
    assert_eq!(cancelled.buffer().contents(), "#!/usr/bin/env ruby\n");
    assert_eq!(cancelled.snippet_active_field(), Some(1));
}
