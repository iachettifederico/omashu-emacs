use std::{fs, path::Path, process::Command};
use my_emacs::{buffer::Buffer, editor::Editor, keys::{Key, KeyBase}};
use serde_json::Value;
use tempfile::tempdir;

fn key(s: &str) -> Key { s.parse().unwrap() }
fn press(editor: &mut Editor, keys: &str) { for key_name in keys.split_whitespace() { editor.handle_key(key(key_name)); } }
fn type_text(editor: &mut Editor, text: &str) { for c in text.chars() { editor.handle_key(Key::named(KeyBase::Char(c))); } }
fn recordings() -> Value { serde_json::from_str(include_str!("../fixtures/consult-m14.json")).unwrap() }
fn recorded(name: &str) -> Value { recordings().as_array().unwrap().iter().find(|case| case["name"] == name).unwrap().clone() }
fn candidates(snapshot: &Value, root: &Path) -> Vec<String> {
    snapshot["candidates"].as_array().unwrap().iter().map(|candidate| candidate.as_str().unwrap().replace("<RUN>", &root.display().to_string())).collect()
}

/// Replays the three consult-buffer oracle cases through the public Editor API.
fn consult_buffer_editor(with_sources: bool) -> (Editor, tempfile::TempDir) {
    let root = tempdir().unwrap();
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.set_data_directory(root.path().join("data"));
    editor.get_or_create_buffer("m14 alpha");
    editor.get_or_create_buffer("m14 beta");
    editor.select_or_create_buffer("m14 beta");
    editor.select_or_create_buffer("m14 alpha");
    if with_sources {
        let source = root.path().join(".cache/consult-m14/recent.txt");
        let marked = root.path().join(".cache/consult-m14/marked.txt");
        fs::create_dir_all(source.parent().unwrap()).unwrap();
        fs::write(&source, "recent text\n").unwrap();
        fs::write(&marked, "marked text\n").unwrap();
        editor.find_file(&source).unwrap();
        editor.kill_current_buffer();
        editor.select_or_create_buffer("m14 alpha");
        fs::create_dir_all(root.path().join("data")).unwrap();
        fs::write(root.path().join("data/bookmarks"), format!("M14 mark\t{}\t0\n", marked.display())).unwrap();
    }
    (editor, root)
}

#[test]
fn replays_consult_buffer_sources_preview_and_quit_recording() {
    let case = recorded("consult-buffer lists buffers recent files and bookmarks with preview and quit");
    let initial = &case["snapshots"][0];
    let preview = &case["snapshots"][1];
    let (mut editor, root) = consult_buffer_editor(true);
    press(&mut editor, "C-x b");
    assert!(editor.minibuffer().unwrap().display_prompt.ends_with(initial["prompt"].as_str().unwrap()));
    assert_eq!(editor.minibuffer().unwrap().candidates.iter().map(|candidate| candidate.text.clone()).collect::<Vec<_>>(), candidates(initial, root.path()));
    press(&mut editor, "C-n");
    assert_eq!(editor.minibuffer().unwrap().candidates.iter().find(|candidate| candidate.selected).unwrap().text, preview["candidates"][1].as_str().unwrap());
    assert_eq!(editor.buffer().name(), preview["windows"][0]["buffer"].as_str().unwrap());
    press(&mut editor, "C-g");
    assert_eq!(editor.buffer().name(), "m14 alpha");
}

#[test]
fn replays_consult_buffer_accept_recording() {
    let case = recorded("consult-buffer accepts selected buffer");
    let preview = &case["snapshots"][0];
    let (mut editor, _root) = consult_buffer_editor(false);
    press(&mut editor, "C-x b C-n");
    assert!(editor.minibuffer().unwrap().display_prompt.ends_with(preview["prompt"].as_str().unwrap()));
    assert_eq!(editor.minibuffer().unwrap().candidates.iter().map(|candidate| candidate.text.clone()).collect::<Vec<_>>(), candidates(preview, Path::new("")));
    assert_eq!(editor.buffer().name(), preview["windows"][0]["buffer"].as_str().unwrap());
    press(&mut editor, "RET");
    assert_eq!(editor.buffer().name(), "*scratch*");
}

#[test]
fn replays_consult_buffer_recent_and_bookmark_accept_recordings() {
    for (name, moves, expected) in [
        ("consult-buffer accepts recent file and bookmark", 4, "recent text\n"),
        ("consult-buffer accepts bookmark", 5, "marked text\n"),
    ] {
        let case = recorded(name);
        let snapshot = &case["snapshots"][0];
        let (mut editor, root) = consult_buffer_editor(true);
        press(&mut editor, "C-x b");
        for _ in 0..moves { press(&mut editor, "C-n"); }
        assert_eq!(editor.minibuffer().unwrap().candidates.iter().find(|candidate| candidate.selected).unwrap().text, candidates(snapshot, root.path())[moves], "{name}");
        assert_eq!(editor.buffer().name(), "m14 alpha", "{name}: source movement does not preview a file");
        press(&mut editor, "RET");
        assert_eq!(editor.buffer().contents(), expected, "{name}");
        assert!(root.path().join("data/recentf").is_file(), "{name}: visited files persist with a data directory");
    }
}

#[test]
fn recent_files_are_not_persisted_without_a_data_directory() {
    let root = tempdir().unwrap();
    let path = root.path().join("visited.txt");
    fs::write(&path, "visited\n").unwrap();
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.find_file(&path).unwrap();
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1, "library editors never persist recent files without a data directory");
}

#[test]
fn replays_consult_buffer_other_window_recording() {
    let case = recorded("consult-buffer-other-window previews accepts and quits");
    let initial = &case["snapshots"][0];
    let preview = &case["snapshots"][1];
    let (mut editor, _root) = consult_buffer_editor(false);
    press(&mut editor, "C-x 4 b");
    assert!(editor.minibuffer().unwrap().display_prompt.ends_with(initial["prompt"].as_str().unwrap()));
    assert_eq!(editor.minibuffer().unwrap().candidates.iter().map(|candidate| candidate.text.clone()).collect::<Vec<_>>(), candidates(initial, Path::new("")));
    press(&mut editor, "C-n");
    assert_eq!(editor.minibuffer().unwrap().candidates.iter().find(|candidate| candidate.selected).unwrap().text, preview["candidates"][1].as_str().unwrap());
    assert_eq!(editor.buffer().name(), preview["windows"][1]["buffer"].as_str().unwrap());
    press(&mut editor, "RET");
    assert_eq!(editor.buffer().name(), "*scratch*");
}

#[test]
fn consult_find_and_ripgrep_use_the_project_root() {
    let temp = tempdir().unwrap(); let root = temp.path().join("project");
    fs::create_dir_all(root.join("nested")).unwrap();
    fs::write(root.join("README.md"), "readme\n").unwrap();
    fs::write(root.join("nested/needle.rs"), "fn needle() {}\n").unwrap();
    assert!(Command::new("git").args(["init", "-q"]).arg(&root).status().unwrap().success());
    let mut editor = Editor::new(Buffer::open(root.join("README.md")).unwrap()).unwrap();
    editor.handle_key(key("C-c")); editor.handle_key(key("f"));
    type_text(&mut editor, "needle");
    assert_eq!(editor.minibuffer().unwrap().candidates.iter().map(|c| c.text.as_str()).collect::<Vec<_>>(), ["nested/needle.rs"]);
    editor.handle_key(key("C-g"));
    editor.handle_key(key("C-c")); editor.handle_key(key("r"));
    assert!(editor.minibuffer().unwrap().display_prompt.contains("Ripgrep (Project project): #"));
}

#[test]
fn consult_imenu_uses_ruby_definition_labels_and_quit_restores_point() {
    let temp = tempdir().unwrap(); let path = temp.path().join("symbols.rb");
    fs::write(&path, "class Thing\n  def alpha\n  end\n  def beta\n  end\nend\n").unwrap();
    let mut editor = Editor::new(Buffer::open(path).unwrap()).unwrap();
    editor.handle_key(key("C-c")); editor.handle_key(key("m"));
    assert_eq!(editor.minibuffer().unwrap().candidates.iter().map(|c| c.text.as_str()).collect::<Vec<_>>(), ["Thing", "Thing#alpha", "Thing#beta"]);
    editor.handle_key(key("C-n")); editor.handle_key(key("C-n"));
    assert_eq!(editor.buffer().point().0, 3);
    editor.handle_key(key("RET"));
    assert_eq!(editor.buffer().point().0, 3, "RET keeps the selected definition's preview point");
}
