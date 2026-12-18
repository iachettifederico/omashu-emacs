use std::{path::Path, str::FromStr};

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::{Key, KeyBase}};

fn press(editor: &mut Editor, keys: &str) {
    for key in keys.split_whitespace() { editor.handle_key(Key::from_str(key).unwrap()); }
}

fn type_text(editor: &mut Editor, text: &str) {
    for character in text.chars() { editor.handle_key(Key::named(KeyBase::Char(character))); }
}

fn fixture() -> tempfile::TempDir {
    let directory = tempfile::tempdir().unwrap();
    for (name, contents) in [
        ("alpha.txt", "alpha\n"),
        ("beta.txt", "beta\n"),
        (".hidden", "hidden\n"),
        ("#autosave#", "autosave\n"),
    ] { std::fs::write(directory.path().join(name), contents).unwrap(); }
    std::fs::create_dir(directory.path().join("alpha-dir")).unwrap();
    directory
}

fn dired(directory: &Path) -> Editor {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.dired(directory);
    editor
}

#[test]
fn omit_toggle_is_buffer_local_preserves_visible_file_and_reports_hidden_entries() {
    let directory = fixture();
    let mut editor = dired(directory.path());
    assert!(!editor.buffer().contents().contains(".hidden"));
    let hint = editor.dired_header_hint().unwrap();
    assert!(hint.ends_with(" (2 hidden — . to show)"), "{hint}");

    press(&mut editor, "n");
    let selected = editor.buffer().line_text(editor.buffer().point().0).unwrap().to_owned();
    press(&mut editor, ".");
    assert!(editor.buffer().contents().contains(".hidden"));
    assert_eq!(editor.buffer().line_text(editor.buffer().point().0), Some(selected.clone()));
    assert!(editor.dired_header_hint().is_some(), "free-space remains display-only when omit is off");

    press(&mut editor, ".");
    assert!(!editor.buffer().contents().contains(".hidden"));
    assert_eq!(editor.buffer().line_text(editor.buffer().point().0), Some(selected));

    press(&mut editor, ".");
    let unomitted_name = editor.buffer().name().to_owned();
    let other = fixture();
    editor.dired(other.path());
    assert!(!editor.buffer().contents().contains(".hidden"), "new Dired buffers keep omit enabled");
    assert!(editor.switch_to_buffer(&unomitted_name));
    assert!(editor.buffer().contents().contains(".hidden"), ". is local to its Dired buffer");
}

#[test]
fn empty_omit_pattern_still_shows_free_space_header_hint() {
    let directory = tempfile::tempdir().unwrap();
    let editor = dired(directory.path());
    assert!(editor.dired_header_hint().unwrap().ends_with(" available)"));
}

#[test]
fn narrow_filters_by_plain_substring_keeps_or_quits_and_refresh_restores_everything() {
    let directory = fixture();
    let mut editor = dired(directory.path());

    press(&mut editor, "/");
    assert_eq!(editor.minibuffer().unwrap().display_prompt, "Filter: ");
    type_text(&mut editor, "alpha");
    assert!(editor.buffer().contents().contains("alpha.txt"));
    assert!(!editor.buffer().contents().contains("beta.txt"));
    press(&mut editor, "RET");
    assert!(editor.minibuffer().is_none());
    assert!(!editor.buffer().contents().contains("beta.txt"));

    press(&mut editor, "g");
    assert!(editor.buffer().contents().contains("beta.txt"));

    press(&mut editor, "/");
    type_text(&mut editor, "missing");
    assert_eq!(editor.buffer().contents().lines().count(), 1);
    press(&mut editor, "C-g");
    assert!(editor.buffer().contents().contains("beta.txt"));
}

// dired-m7 L26 (user): "Change the omit mode to use `.` instead of `H-.`" - `.` is bound only in dired.
#[test]
fn dot_toggles_omit_only_in_dired_and_still_types_elsewhere() {
    let mut editor = omashu_emacs::editor::Editor::new(omashu_emacs::buffer::Buffer::new()).unwrap();
    editor.handle_key(omashu_emacs::keys::Key::named(omashu_emacs::keys::KeyBase::Char('.')));
    assert_eq!(editor.buffer().contents(), ".", "outside dired `.` self-inserts");
}
