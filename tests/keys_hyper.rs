//! S1 (odd/tasks/editing-m3.md): the Menu key holds Super+Alt+Ctrl; translate to Hyper
//! exactly like the user's config (§ Global keybindings / Menu key as Hyper).

use std::{fs, str::FromStr};

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::{translate_hyper, Key}};
use tempfile::tempdir;

fn key(notation: &str) -> Key {
    Key::from_str(notation).expect("valid key notation")
}

fn translated(notation: &str) -> String {
    translate_hyper(key(notation)).to_string()
}

#[test]
fn menu_letter_is_hyper_letter() {
    // "holding Menu and pressing d repeatedly sends H-d every time"
    assert_eq!(translated("C-M-s-d"), "H-d");
}

#[test]
fn shift_survives_on_letters_and_is_consumed_by_symbols() {
    // "Menu-S-d is H-S-d"
    assert_eq!(translated("C-M-s-S-d"), "H-S-d");
    // "Menu-0 is H-0, Menu-S-0 is H-)": the front end delivers the shifted symbol ")"
    assert_eq!(translated("C-M-s-0"), "H-0");
    assert_eq!(translated("C-M-s-)"), "H-)");
}

#[test]
fn named_keys_in_the_config_list_translate() {
    assert_eq!(translated("C-M-s-<up>"), "H-<up>");
    assert_eq!(translated("C-M-s-S-<down>"), "H-S-<down>");
    assert_eq!(translated("C-M-s-<f5>"), "H-<f5>");
    assert_eq!(translated("C-M-s-<return>"), "H-<return>");
    assert_eq!(translated("C-M-s--"), "H--");
    assert_eq!(translated("C-M-s-["), "H-[");
}

#[test]
fn other_combinations_are_untouched() {
    assert_eq!(translated("C-M-d"), "C-M-d", "no Super: not the Menu key");
    assert_eq!(translated("s-d"), "s-d");
    assert_eq!(translated("C-M-s-é"), "C-M-s-é", "keys outside the config list stay as they are");
    assert_eq!(translated("d"), "d");
}

#[test]
fn hyper_bindings_work_through_the_editor() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("file.txt");
    fs::write(&path, "hello\n").unwrap();
    let mut editor = Editor::new(Buffer::open(&path).unwrap()).unwrap();
    editor.handle_key(key("x"));
    editor.handle_key(key("C-M-s-s")); // Menu-s, bound to save-buffer as H-s
    assert_eq!(fs::read_to_string(&path).unwrap(), "xhello\n");
    assert!(editor.echo_message().starts_with("Wrote "), "{}", editor.echo_message());
}

// editing-essentials-m9 L7 (user): "C-M-s- should be translated to H-" - the screenshot showed
// "C-M-s-E is undefined": Menu+Shift+e arrives as the uppercase character, Shift consumed by it.
#[test]
fn menu_shift_letter_translates_to_hyper_uppercase() {
    assert_eq!(translate_hyper(key("C-M-s-E")), key("H-E"));
    assert_eq!(translate_hyper(key("C-M-s-e")), key("H-e"));
}

#[test]
fn menu_shift_e_runs_contract_region_binding() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.handle_key(key("C-M-s-E"));
    assert!(!editor.echo_message().contains("undefined"), "{}", editor.echo_message());
}
