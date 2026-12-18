use std::{fs, path::Path, process::Command};
use omashu_emacs::{buffer::Buffer, editor::Editor, keys::{Key, KeyBase}};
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
    omashu_emacs::project::reset_consult_file_enumeration_count();
    editor.handle_key(key("C-c")); editor.handle_key(key("f"));
    type_text(&mut editor, "needle");
    assert_eq!(editor.minibuffer().unwrap().candidates.iter().map(|c| c.text.as_str()).collect::<Vec<_>>(), ["nested/needle.rs"]);
    assert_eq!(omashu_emacs::project::consult_file_enumeration_count(), 1, "opening consult-find enumerates once; filtering is in-memory");
    editor.handle_key(key("C-g"));
    editor.handle_key(key("C-c")); editor.handle_key(key("r"));
    assert!(editor.minibuffer().unwrap().display_prompt.contains("Ripgrep (Project project): #"));
}

#[test]
fn filtered_consult_previews_follow_the_selected_candidate() {
    let (mut editor, _root) = consult_buffer_editor(false);
    press(&mut editor, "C-x b");
    type_text(&mut editor, "m14");
    press(&mut editor, "C-n");
    let selected = editor.minibuffer().unwrap().candidates.into_iter().find(|candidate| candidate.selected).unwrap().text;
    assert_eq!(editor.buffer().name(), selected, "consult-buffer previews the filtered selection");

    let temp = tempdir().unwrap();
    let path = temp.path().join("symbols.rs");
    fs::write(&path, "struct M14Thing;\n\nimpl M14Thing {\n    fn alpha() {}\n\n    fn beta() {}\n}\n").unwrap();
    let mut editor = Editor::new(Buffer::open(path).unwrap()).unwrap();
    press(&mut editor, "C-c m");
    type_text(&mut editor, "beta");
    let selected = editor.minibuffer().unwrap().candidates.into_iter().find(|candidate| candidate.selected).unwrap().text;
    assert!(selected.contains("beta"));
    assert!(editor.buffer().line_text(editor.buffer().point().0).unwrap().contains("beta"), "consult-imenu previews the filtered selection");
}

#[test]
fn replays_consult_imenu_tree_sitter_preview_and_quit_recordings() {
    for (name, file, source) in [
        ("consult-imenu Ruby ts-mode groups definitions previews accepts and quits", "symbols.rb", "class M14Thing\n  def alpha\n  end\n\n  def beta\n  end\nend\n"),
        ("consult-imenu JavaScript ts-mode groups definitions previews accepts and quits", "symbols.js", "class M14Thing {\n  alpha() {}\n\n  beta() {}\n}\n"),
        ("consult-imenu Rust ts-mode groups definitions previews accepts and quits", "symbols.rs", "struct M14Thing;\n\nimpl M14Thing {\n    fn alpha() {}\n\n    fn beta() {}\n}\n"),
    ] {
        let case = recorded(name);
        let initial = &case["snapshots"][0];
        let preview = &case["snapshots"][1];
        let temp = tempdir().unwrap(); let path = temp.path().join(file);
        fs::write(&path, source).unwrap();
        let mut editor = Editor::new(Buffer::open(path).unwrap()).unwrap();
        press(&mut editor, "C-c m");
        assert_eq!(editor.minibuffer().unwrap().candidates.iter().map(|candidate| candidate.text.as_str()).collect::<Vec<_>>(), candidates(initial, Path::new("")), "{name}: candidates and grouping");
        press(&mut editor, "C-n C-n");
        assert_eq!(editor.buffer().point_char_index(), preview["windows"][0]["point"].as_u64().unwrap() as usize - 1, "{name}: recorded preview point");
        press(&mut editor, "C-g");
        assert_eq!(editor.buffer().point_char_index(), 0, "{name}: C-g restores point");
        press(&mut editor, "C-c m C-n C-n RET");
        assert!(editor.minibuffer().is_none(), "{name}: RET finishes imenu");
        assert_eq!(editor.buffer().point_char_index(), preview["windows"][0]["point"].as_u64().unwrap() as usize - 1, "{name}: RET lands at the recorded point");
    }
}

fn consult_ripgrep_editor() -> (Editor, tempfile::TempDir) {
    let root = tempdir().unwrap();
    fs::write(root.path().join("alpha.txt"), "alpha needle\n").unwrap();
    fs::write(root.path().join("beta.txt"), "beta needle\n").unwrap();
    assert!(Command::new("git").args(["init", "-q"]).arg(root.path()).status().unwrap().success());
    (Editor::new(Buffer::open(root.path().join("alpha.txt")).unwrap()).unwrap(), root)
}

fn wait_for_ripgrep(editor: &mut Editor) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while std::time::Instant::now() < deadline {
        editor.poll_processes();
        if editor.minibuffer().is_some_and(|view| !view.candidates.is_empty()) { return; }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("consult-ripgrep did not produce candidates");
}

fn assert_ripgrep_candidates(view: &omashu_emacs::minibuffer::MinibufferView, snapshot: &Value) {
    let mut actual = view.candidates.iter().map(|candidate| candidate.text.as_str()).collect::<Vec<_>>();
    let mut expected = snapshot["candidates"].as_array().unwrap().iter().map(|candidate| candidate.as_str().unwrap()).collect::<Vec<_>>();
    actual.sort_unstable();
    expected.sort_unstable();
    assert_eq!(actual, expected);
}

fn select_ripgrep_candidate(editor: &mut Editor, snapshot: &Value) {
    let expected = snapshot["candidates"][snapshot["vertico_index"].as_u64().unwrap() as usize].as_str().unwrap();
    let candidates = editor.minibuffer().unwrap().candidates.len();
    for key in ["C-n", "C-p"] {
        for _ in 0..candidates {
            if editor.minibuffer().unwrap().candidates.iter().find(|candidate| candidate.selected).unwrap().text == expected { return; }
            press(editor, key);
        }
    }
    panic!("ripgrep candidate {expected:?} was not selectable");
}

#[test]
fn replays_consult_ripgrep_plain_preview_and_quit_recording() {
    let case = recorded("consult-ripgrep plain input shows path line text candidates and previews selection");
    let plain = &case["snapshots"][1]; let next = &case["snapshots"][2];
    let (mut editor, _root) = consult_ripgrep_editor();
    press(&mut editor, "C-c r"); type_text(&mut editor, "needle"); wait_for_ripgrep(&mut editor);
    assert_ripgrep_candidates(&editor.minibuffer().unwrap(), plain);
    select_ripgrep_candidate(&mut editor, plain);
    assert_eq!(editor.buffer().name(), plain["windows"][0]["buffer"].as_str().unwrap().trim_start_matches(" Preview:"), "recorded candidate previews its file");
    assert_eq!(editor.buffer().point_char_index(), plain["windows"][0]["point"].as_u64().unwrap() as usize - 1, "preview point is the recorded match");
    select_ripgrep_candidate(&mut editor, next);
    assert_eq!(editor.buffer().name(), next["windows"][0]["buffer"].as_str().unwrap());
    assert_eq!(editor.buffer().point_char_index(), next["windows"][0]["point"].as_u64().unwrap() as usize - 1);
    press(&mut editor, "C-g");
    assert_eq!(editor.buffer().name(), "alpha.txt");
    assert_eq!(editor.buffer().point_char_index(), 0, "quit restores the original buffer and point");
}

#[test]
fn replays_consult_ripgrep_split_filter_recording() {
    let case = recorded("consult-ripgrep split filter uses orderless locally");
    let snapshot = &case["snapshots"][0];
    let (mut editor, _root) = consult_ripgrep_editor();
    press(&mut editor, "C-c r"); type_text(&mut editor, "needle#beta"); wait_for_ripgrep(&mut editor);
    let view = editor.minibuffer().unwrap();
    assert!(view.display_prompt.contains("Ripgrep (Project "));
    assert!(view.display_prompt.ends_with(snapshot["contents"].as_str().unwrap()));
    assert_ripgrep_candidates(&view, snapshot);
    select_ripgrep_candidate(&mut editor, snapshot);
    assert_eq!(editor.buffer().name(), snapshot["windows"][0]["buffer"].as_str().unwrap().trim_start_matches(" Preview:"), "filtered candidate previews its file");
    press(&mut editor, "C-g");
    assert_eq!(editor.buffer().name(), "alpha.txt");
}

#[test]
fn replays_consult_ripgrep_return_recording() {
    let case = recorded("consult-ripgrep RET jumps to selected result");
    let selected = &case["snapshots"][1];
    let (mut editor, _root) = consult_ripgrep_editor();
    press(&mut editor, "C-c r"); type_text(&mut editor, "needle"); wait_for_ripgrep(&mut editor);
    select_ripgrep_candidate(&mut editor, selected);
    press(&mut editor, "RET");
    assert!(editor.minibuffer().is_none());
    assert_eq!(editor.buffer().name(), selected["windows"][0]["buffer"].as_str().unwrap());
    assert_eq!(editor.buffer().point_char_index(), selected["windows"][0]["point"].as_u64().unwrap() as usize - 1);
}
