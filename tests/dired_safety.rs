use std::{fs, path::Path};

use my_emacs::{buffer::Buffer, editor::Editor, keys::{Key, KeyBase}};

fn fixture() -> tempfile::TempDir {
    let directory = tempfile::tempdir().unwrap();
    fs::write(directory.path().join("alpha.txt"), "alpha\n").unwrap();
    fs::write(directory.path().join("beta.txt"), "beta\n").unwrap();
    fs::create_dir(directory.path().join("subdir")).unwrap();
    fs::create_dir(directory.path().join("nonempty")).unwrap();
    fs::write(directory.path().join("nonempty/child"), "child\n").unwrap();
    #[cfg(unix)] std::os::unix::fs::symlink("alpha.txt", directory.path().join("alpha-link")).unwrap();
    directory
}

fn press(editor: &mut Editor, notation: &str) { editor.handle_key(notation.parse::<Key>().unwrap()); }
fn type_text(editor: &mut Editor, text: &str) { for character in text.chars() { editor.handle_key(Key::named(KeyBase::Char(character))); } }
fn dired(directory: &Path) -> Editor { let mut editor = Editor::new(Buffer::new()).unwrap(); editor.dired(directory); editor }
fn alpha(editor: &mut Editor) { for _ in 0..3 { press(editor, "n"); } }
fn tree(root: &Path) -> String {
    fn visit(root: &Path, directory: &Path, rows: &mut Vec<String>) {
        let mut entries = fs::read_dir(directory).unwrap().collect::<Result<Vec<_>, _>>().unwrap();
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let path = entry.path();
            let metadata = fs::symlink_metadata(&path).unwrap();
            let relative = path.strip_prefix(root).unwrap().to_string_lossy();
            let target = if metadata.file_type().is_symlink() { format!(" -> {}", fs::read_link(&path).unwrap().display()) } else { String::new() };
            rows.push(format!("{relative} {}{target}", metadata.len()));
            if metadata.is_dir() { visit(root, &path, rows); }
        }
    }
    let mut rows = Vec::new(); visit(root, root, &mut rows); rows.join("\n")
}

#[cfg(unix)]
#[test]
fn deleting_a_symlink_removes_only_the_link() {
    let directory = fixture();
    let mut editor = dired(directory.path());
    // `alpha-link` follows the two directories in this compact fixture.
    for _ in 0..2 { press(&mut editor, "n"); }
    press(&mut editor, "D"); type_text(&mut editor, "yes"); press(&mut editor, "RET");
    assert!(!directory.path().join("alpha-link").exists());
    assert_eq!(fs::read_to_string(directory.path().join("alpha.txt")).unwrap(), "alpha\n");
}

#[test]
fn negative_and_quit_confirmations_leave_the_tree_unchanged() {
    for (operation, answer) in [("D", "n"), ("D", "C-g"), ("d x", "n"), ("d x", "C-g"), ("R beta.txt RET", "n"), ("R beta.txt RET", "C-g"), ("C beta.txt RET", "n"), ("C beta.txt RET", "C-g")] {
        let directory = fixture(); let before = tree(directory.path()); let mut editor = dired(directory.path()); alpha(&mut editor);
        for key in operation.split_whitespace() { if key == "RET" { press(&mut editor, key); } else if key.len() == 1 { press(&mut editor, key); } else { type_text(&mut editor, key); } }
        if answer == "C-g" { press(&mut editor, answer); } else { press(&mut editor, answer); }
        assert_eq!(tree(directory.path()), before, "{operation} / {answer}");
    }
}

#[test]
fn copy_and_rename_can_target_a_subdirectory() {
    let directory = fixture();
    let mut editor = dired(directory.path()); alpha(&mut editor);
    press(&mut editor, "C"); type_text(&mut editor, "subdir/copied.txt"); press(&mut editor, "RET");
    assert_eq!(fs::read_to_string(directory.path().join("subdir/copied.txt")).unwrap(), "alpha\n");
    press(&mut editor, "R"); type_text(&mut editor, "subdir/renamed.txt"); press(&mut editor, "RET");
    assert!(!directory.path().join("alpha.txt").exists());
    assert_eq!(fs::read_to_string(directory.path().join("subdir/renamed.txt")).unwrap(), "alpha\n");
}

#[test]
fn nonempty_directory_deletion_is_refused_without_changes() {
    let directory = fixture(); let before = tree(directory.path()); let mut editor = dired(directory.path());
    // Initial point is `nonempty`; it is the first directory alphabetically.
    press(&mut editor, "D"); type_text(&mut editor, "yes"); press(&mut editor, "RET");
    assert_eq!(editor.echo_message(), format!("Refusing to delete non-empty directory {} without recursive-deletion confirmation", directory.path().join("nonempty").display()));
    assert_eq!(tree(directory.path()), before);
}

#[test]
fn refresh_resorts_an_in_place_copy_and_preserves_marks() {
    let directory = fixture(); let mut editor = dired(directory.path()); alpha(&mut editor);
    press(&mut editor, "m"); // marked alpha, point advances to beta
    press(&mut editor, "p");
    press(&mut editor, "C"); type_text(&mut editor, "copied.txt"); press(&mut editor, "RET");
    let before = editor.buffer().contents();
    assert!(before.find("copied.txt").unwrap() < before.find("alpha.txt").unwrap(), "copy is inserted near point: {before}");
    press(&mut editor, "g");
    let after = editor.buffer().contents();
    assert!(after.find("alpha.txt").unwrap() < after.find("copied.txt").unwrap(), "g re-lists sorted: {after}");
    assert!(after.contains("* alpha.txt"), "marks survive g (unrecorded in dired.json; preserving current behavior): {after}");
}
