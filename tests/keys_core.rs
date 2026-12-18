use std::{fs, str::FromStr};

use omashu_emacs::{
    buffer::Buffer,
    keys::{
        default_global_keymap, run_builtin, self_insert, DispatchOutcome, Dispatcher, Key,
        KeyBase, KeySequence, Keymap, Lookup,
    },
};
use tempfile::tempdir;

fn keys(value: &str) -> KeySequence {
    value.parse().unwrap()
}

fn key(value: &str) -> Key {
    value.parse().unwrap()
}

#[test]
fn parses_and_prints_emacs_key_notation() {
    for notation in [
        "C-x C-s",
        "H-s",
        "C-c h",
        "M-x",
        "<f5>",
        "H-S-<up>",
        "C-<return>",
        "RET",
        "DEL",
        "TAB",
        "SPC",
    ] {
        assert_eq!(KeySequence::from_str(notation).unwrap().to_string(), notation);
    }
    for invalid in ["", "C-", "C-x nope", "<f13>", "C-<bogus>", "C-x  C-s"] {
        assert!(KeySequence::from_str(invalid).is_err(), "{invalid}");
    }
}

#[test]
fn keymap_reports_prefixes_and_replaces_conflicting_bindings() {
    let mut map = Keymap::new();
    map.bind(keys("C-x C-s"), "save-buffer");
    assert_eq!(map.lookup(&keys("C-x")), Lookup::Prefix);
    assert_eq!(map.lookup(&keys("C-x C-s")), Lookup::Command("save-buffer".into()));

    map.bind(keys("C-x"), "exchange-point-and-mark");
    assert_eq!(map.lookup(&keys("C-x")), Lookup::Command("exchange-point-and-mark".into()));
    assert_eq!(map.lookup(&keys("C-x C-s")), Lookup::Unbound);

    map.bind(keys("C-x C-f"), "find-file");
    assert_eq!(map.lookup(&keys("C-x")), Lookup::Prefix);
    assert_eq!(map.lookup(&keys("C-x C-f")), Lookup::Command("find-file".into()));
}

#[test]
fn dispatcher_handles_prefixes_undefined_keys_and_quit() {
    let mut map = Keymap::new();
    map.bind(keys("C-x C-s"), "save-buffer");
    let mut dispatcher = Dispatcher::new(map);

    assert_eq!(dispatcher.feed(key("C-x")), DispatchOutcome::Pending("C-x-".into()));
    assert_eq!(dispatcher.feed(key("C-s")), DispatchOutcome::Run("save-buffer".into()));
    assert_eq!(dispatcher.feed(key("C-c")), DispatchOutcome::Undefined("C-c is undefined".into()));

    assert_eq!(dispatcher.feed(key("C-x")), DispatchOutcome::Pending("C-x-".into()));
    assert_eq!(dispatcher.feed(key("C-g")), DispatchOutcome::Run("keyboard-quit".into()));
    assert_eq!(dispatcher.feed(key("z")), DispatchOutcome::SelfInsert('z'));

    let mut map = Keymap::new();
    map.bind(keys("C-c h"), "hello");
    let mut dispatcher = Dispatcher::new(map);
    assert_eq!(dispatcher.feed(key("C-c")), DispatchOutcome::Pending("C-c-".into()));
    assert_eq!(dispatcher.feed(key("z")), DispatchOutcome::Undefined("C-c z is undefined".into()));
}

#[test]
fn self_insert_allows_shift_only_but_not_bound_or_modified_keys() {
    let mut dispatcher = Dispatcher::new(default_global_keymap());
    assert_eq!(dispatcher.feed(key("S-a")), DispatchOutcome::SelfInsert('a'));
    assert_eq!(dispatcher.feed(key("C-f")), DispatchOutcome::Run("forward-char".into()));
    // A modified key that is not bound is undefined, not self-inserted.
    assert_eq!(dispatcher.feed(key("M-q")), DispatchOutcome::Undefined("M-q is undefined".into()));
    assert_eq!(dispatcher.feed(key("M-x")), DispatchOutcome::Run("execute-extended-command".into()));

    let mut buffer = Buffer::new();
    self_insert('A', &mut buffer);
    assert_eq!(buffer.line_text(0).as_deref(), Some("A"));
}

#[test]
fn default_bindings_run_their_buffer_commands() {
    let map = default_global_keymap();
    let cases = [
        ("<left>", "backward-char"), ("C-b", "backward-char"),
        ("<right>", "forward-char"), ("C-f", "forward-char"),
        ("<up>", "previous-line"), ("C-p", "previous-line"),
        ("<down>", "next-line"), ("C-n", "next-line"),
        ("C-a", "move-beginning-of-line"), ("C-e", "move-end-of-line"),
        ("RET", "newline"), ("DEL", "delete-backward-char"),
        ("<delete>", "delete-forward-char"),
    ];
    for (binding, command) in cases {
        assert_eq!(map.lookup(&keys(binding)), Lookup::Command(command.into()), "{binding}");
    }

    let mut buffer = Buffer::new();
    buffer.insert_str("ab\ncd");
    run_builtin("move-beginning-of-line", &mut buffer).unwrap().unwrap();
    assert_eq!(buffer.point(), (1, 0));
    run_builtin("forward-char", &mut buffer).unwrap().unwrap();
    run_builtin("backward-char", &mut buffer).unwrap().unwrap();
    assert_eq!(buffer.point(), (1, 0));
    run_builtin("move-end-of-line", &mut buffer).unwrap().unwrap();
    assert_eq!(buffer.point(), (1, 2));
    run_builtin("previous-line", &mut buffer).unwrap().unwrap();
    assert_eq!(buffer.point(), (0, 2));
    run_builtin("next-line", &mut buffer).unwrap().unwrap();
    assert_eq!(buffer.point(), (1, 2));
    run_builtin("delete-backward-char", &mut buffer).unwrap().unwrap();
    assert_eq!(buffer.line_text(1).as_deref(), Some("c"));
    run_builtin("delete-forward-char", &mut buffer).unwrap().unwrap();
    assert_eq!(buffer.line_text(1).as_deref(), Some("c"));
    run_builtin("newline", &mut buffer).unwrap().unwrap();
    assert_eq!(buffer.line_count(), 3);
    assert!(run_builtin("not-a-command", &mut buffer).is_none());
}

#[test]
fn save_binding_writes_the_buffer_and_returns_its_echo_message() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("saved.txt");
    let mut buffer = Buffer::open(&path).unwrap();
    buffer.insert_str("saved");

    let mut dispatcher = Dispatcher::new(default_global_keymap());
    assert_eq!(dispatcher.feed(key("C-x")), DispatchOutcome::Pending("C-x-".into()));
    assert_eq!(dispatcher.feed(key("C-s")), DispatchOutcome::Run("save-buffer".into()));
    let message = run_builtin("save-buffer", &mut buffer).unwrap().unwrap().unwrap();
    assert_eq!(message, format!("Wrote {}", path.display()));
    assert_eq!(fs::read_to_string(path).unwrap(), "saved");
    assert_eq!(default_global_keymap().lookup(&keys("H-s")), Lookup::Command("save-buffer".into()));
}

#[test]
fn named_key_constructor_is_frontend_independent() {
    assert_eq!(Key::named(KeyBase::Left).to_string(), "<left>");
}

// editing-essentials-m9 L7 (user): "C-<right> and C-<left> should jump by word" (Emacs: right-word, left-word).
#[test]
fn control_arrows_move_by_word() {
    let mut editor = omashu_emacs::editor::Editor::new(omashu_emacs::buffer::Buffer::new()).unwrap();
    for character in "one two".chars() { editor.handle_key(omashu_emacs::keys::Key::named(omashu_emacs::keys::KeyBase::Char(character))); }
    editor.handle_key("C-<left>".parse().unwrap());
    assert_eq!(editor.buffer().point_char_index(), 4);
    editor.handle_key("C-<left>".parse().unwrap());
    assert_eq!(editor.buffer().point_char_index(), 0);
    editor.handle_key("C-<right>".parse().unwrap());
    assert_eq!(editor.buffer().point_char_index(), 3);
}
