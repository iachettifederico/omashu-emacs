use std::fs;

use omashu_emacs::{buffer::Buffer, editor::Editor};
use tempfile::tempdir;

#[test]
fn ruby_locals_fall_back_to_defaults_are_per_buffer_and_die_with_the_buffer() {
    let mut editor = Editor::new(Buffer::new()).expect("editor");
    editor.eval_result("Editor.set_default(:m15_value, [:default, 7])", "buffer-local-m15.rb").unwrap();
    assert_eq!(editor.eval_result("Editor.local(:m15_value).inspect", "buffer-local-m15.rb"), Ok("\"[:default, 7]\"".into()));

    editor.eval_result("Editor.setq_local(:m15_value, [:local, 'A'])", "buffer-local-m15.rb").unwrap();
    assert_eq!(editor.eval_result("Editor.local(:m15_value).inspect", "buffer-local-m15.rb"), Ok("\"[:local, \\\"A\\\"]\"".into()));

    editor.select_or_create_buffer("m15-other");
    assert_eq!(editor.eval_result("Editor.local(:m15_value).inspect", "buffer-local-m15.rb"), Ok("\"[:default, 7]\"".into()));
    editor.eval_result("Editor.setq_local(:m15_value, :other)", "buffer-local-m15.rb").unwrap();

    editor.kill_current_buffer();
    editor.select_or_create_buffer("m15-other");
    assert_eq!(editor.eval_result("Editor.local(:m15_value).inspect", "buffer-local-m15.rb"), Ok("\"[:default, 7]\"".into()));
}

#[test]
fn ruby_hooks_fire_after_find_file_and_when_a_major_mode_is_selected() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("hook.rb");
    fs::write(&path, "puts :hook\n").unwrap();
    let mut editor = Editor::new(Buffer::new()).expect("editor");
    editor.eval_result(
        "EVENTS = []; Editor.add_hook(:find_file) { EVENTS << :find_file }; Editor.add_hook(:ruby_mode) { EVENTS << :ruby_mode }",
        "buffer-local-m15.rb",
    ).unwrap();

    editor.set_current_mode_name("ruby-mode");
    editor.find_file(&path).unwrap();

    assert_eq!(editor.eval_result("EVENTS.inspect", "buffer-local-m15.rb"), Ok("\"[:ruby_mode, :find_file, :ruby_mode]\"".into()));
}
