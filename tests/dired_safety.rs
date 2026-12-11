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
            let contents = if metadata.is_file() { format!(" = {:?}", fs::read(&path).unwrap()) } else { String::new() };
            rows.push(format!("{relative} {}{target}{contents}", metadata.len()));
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
        // RET and single-key commands are pressed; longer words are typed into the prompt.
        for key in operation.split_whitespace() { if key == "RET" || key.len() == 1 { press(&mut editor, key); } else { type_text(&mut editor, key); } }
        press(&mut editor, answer);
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
fn opening_dired_does_not_replace_a_modified_same_named_file_buffer() {
    let temporary = tempfile::tempdir().unwrap();
    let directory = temporary.path().join("listing");
    fs::create_dir(&directory).unwrap();
    let file = temporary.path().join("elsewhere").join("listing");
    fs::create_dir(file.parent().unwrap()).unwrap();
    fs::write(&file, "kept").unwrap();
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.find_file(&file).unwrap();
    type_text(&mut editor, "!");
    editor.dired(&directory);
    assert_eq!(editor.buffer().mode_name(), "dired-mode");
    assert!(editor.buffer_names().contains(&"listing<2>".to_owned()));
    assert!(editor.switch_to_buffer("listing"));
    assert_eq!(editor.buffer().contents(), "!kept");
    assert!(editor.buffer().is_modified());
}

#[test]
fn hidden_marks_are_not_operated_on_and_return_when_omit_is_restored() {
    let directory = fixture();
    fs::write(directory.path().join(".hidden"), "hidden\n").unwrap();
    let mut editor = dired(directory.path());
    press(&mut editor, "H-."); // make .hidden visible
    // GNU ls places the dot file after ordinary names in this fixture.
    press(&mut editor, "M->");
    press(&mut editor, "d");
    press(&mut editor, "H-."); // hide the flagged row while it remains marked
    press(&mut editor, "x");
    assert!(directory.path().join(".hidden").exists(), "hidden flags must not be operated on");
    press(&mut editor, "H-.");
    assert!(editor.buffer().contents().contains("D .hidden"), "omit only hides marks; toggling it back restores them: {}", editor.buffer().contents());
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
