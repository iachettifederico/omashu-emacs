use std::{fs, path::Path};

use omashu_emacs::trash::move_to_trash;
use tempfile::tempdir;

fn trash_root(data_home: &Path) -> std::path::PathBuf { data_home.join("Trash") }

#[test]
fn moves_files_and_directories_to_xdg_trash_with_freedesktop_metadata() {
    // SAFETY: this integration-test process has one trash test; no other test reads XDG_DATA_HOME.
    let data_home = tempdir().expect("temporary XDG data home");
    unsafe { std::env::set_var("XDG_DATA_HOME", data_home.path()); }
    let source = tempdir().expect("temporary source directory");

    let spaced = source.path().join("café file.txt");
    fs::write(&spaced, "contents\n").expect("write source file");
    move_to_trash(&spaced).expect("trash non-ASCII file");

    let trash = trash_root(data_home.path());
    assert!(!spaced.exists());
    assert_eq!(fs::read_to_string(trash.join("files/café file.txt")).expect("trashed file"), "contents\n");
    let info = fs::read_to_string(trash.join("info/café file.txt.trashinfo")).expect("trash info");
    assert!(info.starts_with("[Trash Info]\nPath="));
    assert!(info.contains("caf%C3%A9%20file.txt"), "Path is RFC 2396 percent encoded: {info}");
    let deletion_date = info.lines().find_map(|line| line.strip_prefix("DeletionDate=")).expect("DeletionDate");
    assert_eq!(deletion_date.len(), 19);
    for (index, character) in deletion_date.chars().enumerate() {
        match index {
            4 | 7 => assert_eq!(character, '-'),
            10 => assert_eq!(character, 'T'),
            13 | 16 => assert_eq!(character, ':'),
            _ => assert!(character.is_ascii_digit()),
        }
    }

    let same_name = source.path().join("café file.txt");
    fs::write(&same_name, "collision\n").expect("write collision source");
    move_to_trash(&same_name).expect("trash collision file");
    assert_eq!(fs::read_to_string(trash.join("files/café file.txt.2")).expect("collision destination"), "collision\n");
    assert!(trash.join("info/café file.txt.2.trashinfo").is_file());

    let directory = source.path().join("directory name");
    fs::create_dir(&directory).expect("create source directory");
    fs::write(directory.join("nested.txt"), "nested\n").expect("write nested file");
    move_to_trash(&directory).expect("trash directory");
    assert!(!directory.exists());
    assert_eq!(fs::read_to_string(trash.join("files/directory name/nested.txt")).expect("trashed nested file"), "nested\n");
}
