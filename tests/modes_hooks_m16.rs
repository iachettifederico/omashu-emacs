use std::{fs, str::FromStr};

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::Key};
use tempfile::tempdir;

fn key(notation: &str) -> Key { Key::from_str(notation).unwrap() }

#[test]
fn global_minor_modes_toggle_from_ruby_and_m_x_with_emacs_messages() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.eval("EVENTS = []; Editor.define_global_minor_mode(:m16_probe_mode, lighter: \" M16\") { |on| EVENTS << on }", "m16.rb");

    assert_eq!(editor.eval_result("Editor.global_minor_mode?(:m16_probe_mode).to_s", "m16.rb"), Ok("\"false\"".into()));
    editor.run_command_by_name("m16-probe-mode").unwrap();
    assert_eq!(editor.eval_result("[Editor.global_minor_mode?(:m16_probe_mode), EVENTS].inspect", "m16.rb"), Ok("\"[true, [true]]\"".into()));
    assert_eq!(editor.echo_message(), "M16-Probe mode enabled globally");

    editor.handle_key(key("M-x"));
    for character in "m16-probe-mode".chars() { editor.handle_key(Key::named(omashu_emacs::keys::KeyBase::Char(character))); }
    editor.handle_key(key("RET"));
    assert_eq!(editor.eval_result("[Editor.global_minor_mode?(:m16_probe_mode), EVENTS].inspect", "m16.rb"), Ok("\"[false, [true, false]]\"".into()));
    assert_eq!(editor.echo_message(), "M16-Probe mode disabled globally");
}

#[test]
fn native_global_minor_modes_control_their_real_behavior() {
    let mut buffer = Buffer::new();
    buffer.insert_str("()");
    buffer.set_point(1).unwrap();
    let mut editor = Editor::new(buffer).unwrap();

    assert_eq!(editor.eval_result("Editor.global_minor_mode?(:electric_pair_mode).to_s", "m16.rb"), Ok("\"true\"".into()));
    editor.run_command_by_name("electric-pair-mode").unwrap();
    editor.handle_key(key("["));
    assert_eq!(editor.buffer().contents(), "([)", "disabled electric-pair-mode must not add a matching closer");
    editor.run_command_by_name("electric-pair-mode").unwrap();
    editor.handle_key(key("{"));
    assert_eq!(editor.buffer().contents(), "([{})", "enabled electric-pair-mode uses its native pairing path");
}

#[test]
fn after_init_runs_once_after_loading_and_never_for_later_hooks() {
    let directory = tempdir().unwrap();
    let init = directory.path().join("init.rb");
    fs::write(&init, "EVENTS = []; Editor.add_hook(:after_init) { EVENTS << :after_init }").unwrap();
    let mut editor = Editor::new(Buffer::new()).unwrap();

    editor.load_init(&init);
    assert_eq!(editor.eval_result("EVENTS.inspect", "m16.rb"), Ok("\"[:after_init]\"".into()));
    editor.eval("Editor.add_hook(:after_init) { EVENTS << :late }", "m16.rb");
    assert_eq!(editor.eval_result("EVENTS.inspect", "m16.rb"), Ok("\"[:after_init]\"".into()));
    editor.load_init(&init);
    assert_eq!(editor.eval_result("EVENTS.inspect", "m16.rb"), Ok("\"[]\"".into()), "reloading init replaces Ruby state but must not re-run after-init");
}

#[test]
fn advice_wraps_ruby_and_native_commands_for_key_and_m_x_dispatch() {
    let mut buffer = Buffer::new();
    buffer.insert_str("xy");
    buffer.set_point(0).unwrap();
    let mut editor = Editor::new(buffer).unwrap();
    editor.eval(r#"
      EVENTS = []
      Editor.command(:m16_ruby_command) { EVENTS << :ruby_original }
      Editor.bind("C-c m", :m16_ruby_command)
      $ruby_handle = Editor.advise(:m16_ruby_command, :before) { EVENTS << :ruby_before }
      Editor.advise(:m16_ruby_command, :around) { |original, *args| EVENTS << :ruby_around_pre; original.call(*args); EVENTS << :ruby_around_post }
      Editor.advise(:m16_ruby_command, :after) { EVENTS << :ruby_after }
      $native_handle = Editor.advise(:"forward-char", :before) { EVENTS << :native_before }
      Editor.advise(:"forward-char", :around) { |original, *args| EVENTS << :native_around_pre; original.call(*args); EVENTS << :native_around_post }
      Editor.advise(:"forward-char", :after) { EVENTS << :native_after }
    "#, "m16.rb");

    editor.handle_key(key("C-c")); editor.handle_key(key("m"));
    assert_eq!(editor.eval_result("EVENTS.inspect", "m16.rb"), Ok("\"[:ruby_before, :ruby_around_pre, :ruby_original, :ruby_around_post, :ruby_after]\"".into()));
    editor.run_command_by_name("forward-char").unwrap();
    assert_eq!(editor.buffer().point_char_index(), 1);
    assert_eq!(editor.eval_result("EVENTS.inspect", "m16.rb"), Ok("\"[:ruby_before, :ruby_around_pre, :ruby_original, :ruby_around_post, :ruby_after, :native_before, :native_around_pre, :native_around_post, :native_after]\"".into()));

    assert_eq!(editor.eval_result("Editor.remove_advice(:m16_ruby_command, $ruby_handle); Editor.remove_advice(:\"forward-char\", $native_handle); EVENTS.clear; EVENTS.inspect", "m16.rb"), Ok("\"[]\"".into()));
    editor.run_command_by_name("m16_ruby_command").unwrap();
    assert_eq!(editor.eval_result("EVENTS.inspect", "m16.rb"), Ok("\"[:ruby_around_pre, :ruby_original, :ruby_around_post, :ruby_after]\"".into()));
}

#[test]
fn native_around_advice_does_not_double_move_fake_cursors() {
    fn prepared() -> Editor {
        let mut buffer = Buffer::new();
        buffer.insert_str("foo foo foo");
        buffer.set_point(0).unwrap();
        buffer.set_mark_at(3).unwrap();
        let mut editor = Editor::new(buffer).unwrap();
        editor.run_command_by_name("mc/mark-all-like-this").unwrap();
        assert_eq!(editor.multiple_cursor_positions().len(), 2);
        editor
    }
    let mut control = prepared();
    let mut advised = prepared();
    advised.eval(r#"Editor.advise(:"forward-char", :around) { |original| original.call }"#, "advice_mc_regression.rb");
    control.run_command_by_name("forward-char").unwrap();
    advised.run_command_by_name("forward-char").unwrap();
    assert_eq!(advised.buffer().point_char_index(), control.buffer().point_char_index());
    assert_eq!(advised.multiple_cursor_positions(), control.multiple_cursor_positions(), "transparent advice must not mirror a native command twice");
}

#[test]
fn removing_last_native_advice_restores_direct_dispatch() {
    let mut buffer = Buffer::new();
    buffer.insert_str("xy");
    buffer.set_point(0).unwrap();
    let mut editor = Editor::new(buffer).unwrap();
    editor.eval("$handle = Editor.advise(:\"forward-char\", :before) {}", "m16.rb");
    editor.eval("Editor.remove_advice(:\"forward-char\", $handle)", "m16.rb");
    editor.run_command_by_name("forward-char").unwrap();
    assert_eq!(editor.buffer().point_char_index(), 1);
}

#[test]
fn electric_pair_gate_applies_at_all_cursors() {
    let mut buffer = Buffer::new();
    buffer.insert_str("foo foo");
    buffer.set_point(0).unwrap();
    buffer.set_mark_at(3).unwrap();
    let mut editor = Editor::new(buffer).unwrap();
    editor.run_command_by_name("mc/mark-all-like-this").unwrap();
    editor.run_command_by_name("electric-pair-mode").unwrap();
    editor.handle_key(key("("));
    assert_eq!(editor.buffer().contents(), "(foo (foo");
}

#[test]
fn universal_argument_is_a_keymap_command_and_clears_after_insert() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.handle_key(key("C-u"));
    editor.handle_key(key("x"));
    editor.handle_key(key("2"));
    assert_eq!(editor.buffer().contents(), "x2");

    editor.eval("Editor.bind(\"C-u C-t\", :forward_char)", "m16.rb");
    editor.handle_key(key("C-u"));
    editor.handle_key(key("C-t"));
    assert_eq!(editor.buffer().point_char_index(), 2);

    editor.handle_key(key("C-u"));
    editor.handle_key(key("C-h"));
    editor.handle_key(key("B"));
    assert!(editor.minibuffer().is_some(), "C-u C-h B remains available");
}

#[test]
fn advice_runs_for_early_return_yas_commands() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.eval("EVENTS = []; Editor.advise(:\"yas-recompile-all\", :before) { EVENTS << :before }", "m16.rb");
    editor.run_command_by_name("yas-recompile-all").unwrap();
    assert_eq!(editor.eval_result("EVENTS.inspect", "m16.rb"), Ok("\"[:before]\"".into()));
    assert_eq!(editor.echo_message(), "Snippets reloaded");
}

#[test]
fn advised_reload_runs_original() {
    let mut e = Editor::new(Buffer::new()).unwrap();
    e.eval(r#"Editor.advise(:"yas-recompile-all", :before) {}"#, "probe.rb");
    e.run_command_by_name("yas-recompile-all").unwrap();
    assert_eq!(e.echo_message(), "Snippets reloaded");
}

#[test]
fn universal_argument_runs_once_with_mc() {
    let mut b = Buffer::new();
    b.insert_str("foo foo");
    b.set_point(0).unwrap();
    b.set_mark_at(3).unwrap();
    let mut e = Editor::new(b).unwrap();
    e.run_command_by_name("mc/mark-all-like-this").unwrap();
    e.handle_key("C-u".parse().unwrap());
    assert_eq!(e.eval_result("Editor.prefix_argument.to_s", "probe.rb"), Ok("\"4\"".into()));
}
