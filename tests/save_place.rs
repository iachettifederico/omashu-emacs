use std::{fs, path::Path};

use my_emacs::{buffer::Buffer, editor::Editor, keys::Key};
use serde_json::Value;
use tempfile::TempDir;

fn recordings() -> Vec<Value> { serde_json::from_str(include_str!("../fixtures/save-place.json")).unwrap() }
fn recorded(name: &str) -> Value { recordings().into_iter().find(|case| case["name"] == name).unwrap_or_else(|| panic!("missing recording: {name}")) }
fn position(case: &Value, field: &str) -> usize { case[field].as_u64().unwrap_or_else(|| panic!("{} has no numeric {field}", case["name"])) as usize - 1 }

fn file_editor(path: &Path, data: &Path) -> Editor {
    let mut editor = Editor::new(Buffer::open(path).unwrap()).unwrap();
    editor.set_data_directory(data.to_path_buf());
    editor
}

fn file(root: &TempDir, name: &str, contents: &str) -> std::path::PathBuf {
    let path = root.path().join(name);
    fs::write(&path, contents).unwrap();
    path
}

fn places(data: &Path) -> String { fs::read_to_string(data.join("places")).unwrap_or_default() }
fn quit(editor: &mut Editor) { for key in ["C-x", "C-c"] { editor.handle_key(key.parse::<Key>().unwrap()); } }

#[test]
fn replay_kill_revisit_restart_and_shortened_file_recordings() {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();

    let kill = recorded("kill then revisit restores point");
    let kill_path = file(&root, "kill.txt", "alpha\nbeta\ngamma\n");
    let mut editor = file_editor(&kill_path, data.path());
    editor.goto_char(position(&kill, "stored")).unwrap();
    assert!(editor.kill_current_buffer());
    editor.find_file(&kill_path).unwrap();
    assert_eq!(editor.buffer().point_char_index(), position(&kill, "restored"), "{}", kill["name"]);

    let restart = recorded("restart restores point");
    let restart_path = file(&root, "restart.txt", "alpha\nbeta\ngamma\n");
    let mut editor = file_editor(&restart_path, data.path());
    editor.goto_char(position(&restart, "moved")).unwrap();
    assert!(editor.kill_current_buffer());
    quit(&mut editor);
    assert_eq!(data.path().join("places").exists(), restart["places_exists"].as_bool().unwrap(), "{}", restart["name"]);
    let restarted = file_editor(&restart_path, data.path());
    assert_eq!(restarted.buffer().point_char_index(), position(&restart, "restored"), "{}", restart["name"]);

    let shortened = recorded("shortened file clamps saved point");
    let shortened_path = file(&root, "shortened.txt", "0123456789\n");
    let mut editor = file_editor(&shortened_path, data.path());
    editor.goto_char(position(&shortened, "stored")).unwrap();
    assert!(editor.kill_current_buffer());
    fs::write(&shortened_path, "tiny\n").unwrap();
    editor.find_file(&shortened_path).unwrap();
    assert_eq!(editor.buffer().point_char_index(), position(&shortened, "restored"), "{}", shortened["name"]);
}

#[test]
fn replay_start_rename_delete_and_non_file_recordings() {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();

    let start = recorded("buffer start is not stored");
    let start_path = file(&root, "start.txt", "alpha\n");
    let mut editor = file_editor(&start_path, data.path());
    editor.goto_char(position(&start, "moved")).unwrap();
    assert!(editor.kill_current_buffer());
    assert!(start["stored"].is_null(), "{}", start["name"]);
    editor.find_file(&start_path).unwrap();
    assert_eq!(editor.buffer().point_char_index(), position(&start, "restored"), "{}", start["name"]);

    let renamed = recorded("renamed and deleted files are forgotten on save");
    let old = file(&root, "renamed.txt", "alpha\nbeta\n");
    editor.find_file(&old).unwrap();
    editor.goto_char(position(&renamed, "moved")).unwrap();
    assert!(editor.kill_current_buffer());
    let renamed_path = root.path().join("renamed-away.txt");
    fs::rename(&old, &renamed_path).unwrap();
    quit(&mut editor);
    assert!(renamed["old_entry_after_rename"].is_null() && renamed["old_entry_after_save"].is_null(), "{}", renamed["name"]);
    assert!(!places(data.path()).contains(&old.display().to_string()), "{}", renamed["name"]);
    let restarted = file_editor(&renamed_path, data.path());
    assert_eq!(restarted.buffer().point_char_index(), position(&renamed, "renamed_restored"), "{}", renamed["name"]);

    let deleted = recorded("deleted file is forgotten on save");
    let deleted_path = file(&root, "deleted.txt", "alpha\nbeta\n");
    let mut editor = file_editor(&deleted_path, data.path());
    editor.goto_char(position(&deleted, "moved")).unwrap();
    assert!(editor.kill_current_buffer());
    fs::remove_file(&deleted_path).unwrap();
    quit(&mut editor);
    assert!(deleted["old_entry_after_save"].is_null(), "{}", deleted["name"]);
    assert!(!places(data.path()).contains(&deleted_path.display().to_string()), "{}", deleted["name"]);

    let non_file = recorded("non-file buffer is skipped");
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.set_data_directory(data.path().to_path_buf());
    editor.get_or_create_buffer(" *save-place non-file*");
    editor.select_or_create_buffer(" *save-place non-file*");
    editor.insert_current_text("alpha\nbeta");
    editor.goto_char(position(&non_file, "moved")).unwrap();
    assert!(editor.kill_current_buffer());
    assert_eq!(places(data.path()).lines().count(), non_file["entries"].as_u64().unwrap() as usize, "{}", non_file["name"]);
}

#[test]
fn corrupt_or_missing_places_never_crash_or_touch_home_without_a_data_directory() {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let path = file(&root, "note.txt", "alpha\n");
    fs::write(data.path().join("places"), "not a places file\n").unwrap();
    let mut editor = file_editor(&path, data.path());
    assert_eq!(editor.buffer().point_char_index(), 0);
    assert!(editor.kill_current_buffer());

    let home = tempfile::tempdir().unwrap();
    let old_home = std::env::var_os("HOME");
    unsafe { std::env::set_var("HOME", home.path()); }
    let mut library_editor = Editor::new(Buffer::open(&path).unwrap()).unwrap();
    unsafe { match old_home { Some(value) => std::env::set_var("HOME", value), None => std::env::remove_var("HOME") } }
    library_editor.goto_char(3).unwrap();
    assert!(library_editor.kill_current_buffer());
    assert!(fs::read_dir(home.path()).unwrap().next().is_none(), "library editors never write HOME");
}

#[test]
fn places_keep_the_recorded_save_place_limit() {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let limit = recorded("kill then revisit restores point")["limit"].as_u64().unwrap() as usize;
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.set_data_directory(data.path().to_path_buf());
    for index in 0..=limit {
        let path = file(&root, &format!("{index}.txt"), "x\n");
        editor.find_file(&path).unwrap();
        editor.goto_char(1).unwrap();
        assert!(editor.kill_current_buffer());
    }
    assert_eq!(places(data.path()).lines().filter(|line| !line.is_empty()).count(), limit);
}
