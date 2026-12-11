//! Regression tests for the dired findings of the independent verification (dired-m7 L14).
//! Tempdirs only.

use std::{fs, path::Path};

use my_emacs::{buffer::Buffer, editor::Editor, keys::{Key, KeyBase}};

fn press(editor: &mut Editor, notation: &str) { editor.handle_key(notation.parse::<Key>().unwrap()); }
fn type_text(editor: &mut Editor, text: &str) { for character in text.chars() { editor.handle_key(Key::named(KeyBase::Char(character))); } }
fn dired(directory: &Path) -> Editor { let mut editor = Editor::new(Buffer::new()).unwrap(); editor.dired(directory); editor }

// L14 finding 2: omit hiding the entry at point must not panic.
#[test]
fn omit_can_hide_current_entry() {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join(".hidden"), "").unwrap();
    fs::write(root.path().join("visible.txt"), "").unwrap();
    let mut editor = dired(root.path());
    press(&mut editor, "H-.");
    press(&mut editor, "M->"); // visible.txt (last entry)
    press(&mut editor, "p"); // .hidden: point on the entry omit is about to hide
    assert!(editor.buffer().contents().contains(".hidden"), "omit off shows the dotfile");
    assert_eq!(editor.buffer().line_text(editor.buffer().point().0).unwrap().trim(), ".hidden");
    press(&mut editor, "H-.");
    assert!(!editor.buffer().contents().contains(".hidden"));
}

// L14 finding 4: a refused target in a batch delete leaves every target in place.
#[test]
fn batch_delete_validates_every_target_first() {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("a-empty")).unwrap();
    fs::create_dir(root.path().join("b-full")).unwrap();
    fs::write(root.path().join("b-full/keep.txt"), "keep").unwrap();
    let mut editor = dired(root.path());
    press(&mut editor, "m"); // a-empty (first entry after ..)
    press(&mut editor, "m"); // b-full
    press(&mut editor, "D");
    type_text(&mut editor, "yes");
    press(&mut editor, "RET");
    assert!(root.path().join("a-empty").is_dir(), "nothing is deleted when one target is refused");
    assert!(root.path().join("b-full/keep.txt").is_file());
}

// L14 finding 5: a dangling destination symlink still requires overwrite confirmation.
#[cfg(unix)]
#[test]
fn dangling_destination_requires_confirmation() {
    for operation in ["R", "C"] {
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join("a.txt"), "original").unwrap();
        std::os::unix::fs::symlink("missing-target", root.path().join("dest")).unwrap();
        let mut editor = dired(root.path());
        press(&mut editor, operation);
        type_text(&mut editor, "dest");
        press(&mut editor, "RET");
        assert!(editor.minibuffer().is_some(), "{operation}: overwrite question expected");
        press(&mut editor, "C-g");
        assert_eq!(fs::read_link(root.path().join("dest")).unwrap(), Path::new("missing-target"));
        assert!(!root.path().join("missing-target").exists(), "{operation} must not write through the link");
        assert_eq!(fs::read(root.path().join("a.txt")).unwrap(), b"original");
    }
}

// L14 finding 6: a regular file whose name contains " -> " is not a symlink.
#[test]
fn regular_arrow_name_is_not_a_symlink() {
    let entry = my_emacs::dired::parse_listing_line("-rw-r--r-- 1 user group 1 Jan  2  2026 a -> b").unwrap();
    assert_eq!(entry.name, "a -> b");
    assert_eq!(entry.target, None);
}

// L14 finding 8: R/C with several marked files prompt instead of silently doing nothing.
#[test]
fn multiple_marked_transfers_prompt() {
    for operation in ["R", "C"] {
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join("a.txt"), "a").unwrap();
        fs::write(root.path().join("b.txt"), "b").unwrap();
        let mut editor = dired(root.path());
        press(&mut editor, "m");
        press(&mut editor, "m");
        press(&mut editor, operation);
        assert!(editor.minibuffer().is_some(), "{operation}: prompt expected for marked files");
        press(&mut editor, "C-g");
        assert!(root.path().join("a.txt").is_file() && root.path().join("b.txt").is_file());
    }
}

// L14 finding 9: an existing directory destination receives the file under its own name.
#[test]
fn directory_destination_gets_the_basename() {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("sub")).unwrap();
    fs::write(root.path().join("a.txt"), "a").unwrap();
    let mut editor = dired(root.path());
    press(&mut editor, "n"); // from sub (first entry) to a.txt
    press(&mut editor, "C");
    type_text(&mut editor, "sub");
    press(&mut editor, "RET");
    assert_eq!(fs::read(root.path().join("sub/a.txt")).unwrap(), b"a");
    assert!(root.path().join("a.txt").is_file(), "copy keeps the source");
}
