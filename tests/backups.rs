use std::{fs, os::unix::fs::{MetadataExt, PermissionsExt}, path::Path, str::FromStr};

use my_emacs::{buffer::Buffer, editor::Editor, keys::Key};
use serde_json::Value;

fn press(editor: &mut Editor, keys: &str) { for key in keys.split(' ') { editor.handle_key(Key::from_str(key).unwrap()); } }
fn type_text(editor: &mut Editor, text: &str) { for character in text.chars() { editor.handle_key(Key::named(if character == '\n' { my_emacs::keys::KeyBase::Return } else { my_emacs::keys::KeyBase::Char(character) })); } }
fn fixture() -> Vec<Value> { serde_json::from_str(include_str!("../fixtures/backups.json")).unwrap() }
fn backup_name(root: &Path, file: &str, version: usize) -> String { format!("!{}!{}.~{version}~", root.display().to_string().trim_start_matches('/').replace('/', "!"), file.replace('/', "!")) }
fn files(directory: &Path) -> Vec<(String, String)> {
    let mut files = fs::read_dir(directory).unwrap().map(|entry| { let path = entry.unwrap().path(); (path.file_name().unwrap().to_string_lossy().into_owned(), fs::read_to_string(path).unwrap()) }).collect::<Vec<_>>();
    files.sort(); files
}
fn editor(path: &Path, data_directory: &Path) -> Editor { let mut editor = Editor::new(Buffer::open(path).unwrap()).unwrap(); editor.set_data_directory(data_directory.to_path_buf()); editor }

#[test]
fn replays_every_backup_recording_through_save_buffer() {
    let cases = fixture(); assert_eq!(cases.len(), 6);
    let root = tempfile::tempdir().unwrap(); let data = tempfile::tempdir().unwrap(); let backup = data.path().join("backup-files");
    let first = &cases[0]; let file = root.path().join("documents/note.txt"); fs::create_dir_all(file.parent().unwrap()).unwrap(); fs::write(&file, "before").unwrap();
    let mut first_editor = editor(&file, data.path()); first_editor.erase_current_buffer().unwrap(); type_text(&mut first_editor, "after-first"); press(&mut first_editor, "C-x C-s");
    assert_eq!(files(&backup), vec![(backup_name(root.path(), "documents/note.txt", 1), "before".into())], "{}", first["name"]);
    type_text(&mut first_editor, "after-second"); press(&mut first_editor, "H-s");
    assert_eq!(files(&backup), vec![(backup_name(root.path(), "documents/note.txt", 1), "before".into())], "{}", first["name"]);

    let retention = &cases[1]; let file = root.path().join("retention/note.txt"); fs::create_dir_all(file.parent().unwrap()).unwrap(); fs::write(&file, "initial").unwrap();
    for visit in 1..=10 { let mut reopened = editor(&file, data.path()); reopened.erase_current_buffer().unwrap(); type_text(&mut reopened, &format!("save-{visit}\n")); press(&mut reopened, "C-x C-s"); }
    let mut expected = [1, 2, 5, 6, 7, 8, 9, 10].into_iter().map(|version| (backup_name(root.path(), "retention/note.txt", version), if version == 1 { "initial".into() } else { format!("save-{}\n", version - 1) })).collect::<Vec<_>>();
    expected.sort();
    assert_eq!(files(&backup).into_iter().filter(|(name, _)| name.contains("retention")).collect::<Vec<_>>(), expected, "{}", retention["name"]);

    let new_file = root.path().join("new.txt"); let mut new_editor = editor(&new_file, data.path()); type_text(&mut new_editor, "new contents"); press(&mut new_editor, "C-x C-s");
    assert!(!files(&backup).iter().any(|(name, _)| name.contains("new.txt")), "new-file makes no backup");
}

#[test]
fn backup_copy_preserves_identity_content_and_unrelated_files() {
    let root = tempfile::tempdir().unwrap(); let data = tempfile::tempdir().unwrap(); let backup = data.path().join("backup-files"); fs::create_dir_all(&backup).unwrap();
    let target = root.path().join("target.txt"); let link = root.path().join("link.txt"); fs::write(&target, "before").unwrap(); fs::set_permissions(&target, fs::Permissions::from_mode(0o640)).unwrap(); std::os::unix::fs::symlink(&target, &link).unwrap();
    let inode = fs::metadata(&target).unwrap().ino(); let mode = fs::metadata(&target).unwrap().permissions().mode(); let mut link_editor = editor(&link, data.path()); link_editor.erase_current_buffer().unwrap(); type_text(&mut link_editor, "after"); press(&mut link_editor, "C-x C-s");
    // :diverge "User L5: atomic save; hard links see a new inode"
    assert_ne!(fs::metadata(&target).unwrap().ino(), inode); assert_eq!(fs::metadata(&target).unwrap().permissions().mode(), mode); assert_eq!(fs::read_link(&link).unwrap(), target); assert_eq!(fs::read_to_string(&target).unwrap(), "after");
    assert_eq!(files(&backup), vec![(backup_name(root.path(), "target.txt", 1), "before".into())]);
    fs::write(backup.join("unrelated.keep"), "keep").unwrap();
    for version in 2..=10 { let mut reopened = editor(&target, data.path()); type_text(&mut reopened, &version.to_string()); press(&mut reopened, "C-x C-s"); }
    assert_eq!(fs::read_to_string(backup.join("unrelated.keep")).unwrap(), "keep");
}

#[test]
fn unwritable_backup_falls_back_without_preventing_save() {
    let root = tempfile::tempdir().unwrap(); let data = tempfile::tempdir().unwrap(); let file = root.path().join("note.txt"); fs::write(&file, "before").unwrap(); let backup = data.path().join("backup-files"); fs::create_dir_all(&backup).unwrap(); fs::set_permissions(&backup, fs::Permissions::from_mode(0o500)).unwrap();
    let mut editor = editor(&file, data.path()); editor.erase_current_buffer().unwrap(); type_text(&mut editor, "after\n"); press(&mut editor, "C-x C-s");
    assert_eq!(fs::read_to_string(&file).unwrap(), "after\n"); assert!(editor.last_command_error().is_none()); assert_eq!(editor.echo_message(), format!("Cannot write backup file; backing up in {}/%backup%~", data.path().display())); assert_eq!(fs::read_to_string(data.path().join("%backup%~")).unwrap(), "before");
}

#[test]
fn save_survives_when_the_primary_and_fallback_backups_fail() {
    let root = tempfile::tempdir().unwrap(); let data = tempfile::tempdir().unwrap(); let file = root.path().join("note.txt"); fs::write(&file, "before").unwrap(); let backup = data.path().join("backup-files"); fs::create_dir_all(&backup).unwrap(); fs::set_permissions(&backup, fs::Permissions::from_mode(0o500)).unwrap(); fs::set_permissions(data.path(), fs::Permissions::from_mode(0o500)).unwrap();
    let mut editor = editor(&file, data.path()); editor.erase_current_buffer().unwrap(); type_text(&mut editor, "after\n"); press(&mut editor, "C-x C-s");
    assert_eq!(fs::read_to_string(&file).unwrap(), "after\n"); assert!(editor.last_command_error().is_none()); assert_eq!(editor.echo_message(), format!("Cannot write backup file; backing up in {}/%backup%~", data.path().display()));
}

#[test]
fn editors_created_by_the_library_make_no_backups_until_a_data_directory_is_set() {
    let root = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let file = root.path().join("plain.txt");
    std::fs::write(&file, "before\n").unwrap();
    // A library editor must never pick $HOME on its own (only main.rs sets ~/.my-emacs).
    let old_home = std::env::var_os("HOME");
    unsafe { std::env::set_var("HOME", home.path()); }
    let mut editor = my_emacs::editor::Editor::new(my_emacs::buffer::Buffer::open(&file).unwrap()).unwrap();
    unsafe { match old_home { Some(value) => std::env::set_var("HOME", value), None => std::env::remove_var("HOME") } }
    for name in ["x", "C-x", "C-s"] { editor.handle_key(std::str::FromStr::from_str(name).unwrap()); }
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "xbefore\n");
    assert!(std::fs::read_dir(home.path()).unwrap().next().is_none(), "a library editor wrote into HOME");
}
