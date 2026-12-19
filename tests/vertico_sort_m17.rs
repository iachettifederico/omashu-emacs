//! T2/T3 replay coverage: expected rows are always read from the real-Emacs fixture.
use std::fs;

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::{Key, KeyBase}, minibuffer::MinibufferKind};
use serde_json::Value;
use tempfile::tempdir;

fn press(editor: &mut Editor, keys: &str) { for key in keys.split_whitespace() { editor.handle_key(key.parse::<Key>().unwrap()); } }
fn type_text(editor: &mut Editor, text: &str) { for character in text.chars() { editor.handle_key(Key::named(KeyBase::Char(character))); } }
fn case(name: &str) -> Value { serde_json::from_str::<Value>(include_str!("../fixtures/vertico-sort-m17.json")).unwrap().as_array().unwrap().iter().find(|case| case["name"] == name).unwrap().clone() }
fn rows(case: &Value) -> Vec<String> { case["snapshots"][1]["candidates"].as_array().unwrap().iter().map(|row| row.as_str().unwrap().to_owned()).collect() }
fn candidates(editor: &Editor) -> Vec<String> { editor.minibuffer().unwrap().candidates.iter().map(|row| row.text.clone()).collect() }
fn completion(editor: &mut Editor, prompt: &str) { editor.read(prompt, MinibufferKind::Completion(omashu_emacs::completion::Completion::new(vec![".code".into(), "code".into(), "codex".into()])), |_, _| {}); }

#[test]
fn replays_generic_completion_and_its_minibuffer_history() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    completion(&mut editor, "Ruby read: "); type_text(&mut editor, "cod");
    assert_eq!(candidates(&editor), rows(&case("Ruby completion read counterpart without history")));
    press(&mut editor, "C-g");
    completion(&mut editor, "Ruby read: "); type_text(&mut editor, "cod"); press(&mut editor, "C-n C-n RET");
    completion(&mut editor, "Ruby read: "); type_text(&mut editor, "cod");
    assert_eq!(candidates(&editor), rows(&case("Ruby completion read counterpart with history")));
}

#[test]
fn replays_mx_sort_and_extended_command_history() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.eval("Editor.command(:\"code-command\") {}\nEditor.command(:\"codex-command\") {}\nEditor.command(:\".code-command\") {}", "vertico-sort.rb");
    press(&mut editor, "M-x"); type_text(&mut editor, "cod");
    let expected = rows(&case("M-x without history"));
    let actual = candidates(&editor);
    assert_eq!(actual.iter().filter(|name| ["code-command", ".code-command", "codex-command"].contains(&name.as_str())).collect::<Vec<_>>(), expected.iter().filter(|name| ["code-command", ".code-command", "codex-command"].contains(&name.as_str())).collect::<Vec<_>>());
    press(&mut editor, "C-g M-x"); type_text(&mut editor, "codex-command"); press(&mut editor, "RET M-x"); type_text(&mut editor, "cod");
    let expected = rows(&case("M-x with history")); let actual = candidates(&editor);
    assert_eq!(actual.iter().filter(|name| ["code-command", ".code-command", "codex-command"].contains(&name.as_str())).collect::<Vec<_>>(), expected.iter().filter(|name| ["code-command", ".code-command", "codex-command"].contains(&name.as_str())).collect::<Vec<_>>());
}

#[test]
fn replays_file_style_and_file_name_history_through_find_file() {
    let temp = tempdir().unwrap();
    for name in [".code", "code", "codex"] { fs::create_dir(temp.path().join(name)).unwrap(); }
    let mut editor = Editor::new(Buffer::new()).unwrap(); editor.set_current_default_directory(temp.path().to_path_buf());
    press(&mut editor, "C-x C-f"); type_text(&mut editor, "cod");
    assert_eq!(candidates(&editor), rows(&case("Dired create directory without history")));
    press(&mut editor, "C-g C-x C-f"); type_text(&mut editor, "codex/"); press(&mut editor, "RET C-g C-x C-f"); type_text(&mut editor, "cod");
    assert_eq!(candidates(&editor), rows(&case("Dired create directory with history")));
}

#[test]
fn dired_and_ruby_file_prompts_replay_file_style_rows() {
    let temp = tempdir().unwrap();
    for name in [".code", "code", "codex"] { fs::create_dir(temp.path().join(name)).unwrap(); }
    let mut dired = Editor::new(Buffer::new()).unwrap(); dired.open_dired_directory(temp.path().to_path_buf());
    dired.run_command_by_name("dired-create-directory").unwrap(); type_text(&mut dired, "cod");
    assert_eq!(candidates(&dired), rows(&case("Dired create directory without history")));
    press(&mut dired, "C-g");

    let seed = temp.path().join("seed"); fs::write(&seed, "").unwrap();
    let mut ruby = Editor::new(Buffer::open(&seed).unwrap()).unwrap();
    ruby.eval("Editor.command(:ask_file) { Editor.read_file_name('File: ') }; Editor.bind('C-c f', :ask_file)", "vertico-sort.rb");
    press(&mut ruby, "C-c f DEL DEL DEL DEL"); type_text(&mut ruby, "cod");
    assert_eq!(candidates(&ruby), rows(&case("Ruby read_file_name counterpart without history")));
    press(&mut ruby, "C-g");
}

#[test]
fn consult_yank_pop_keeps_its_kill_ring_source_order() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    for entry in ["codex", "code", ".code"] { editor.kill_ring_mut().kill_new(entry); }
    press(&mut editor, "M-y"); type_text(&mut editor, "cod");
    assert_eq!(candidates(&editor), rows(&case("consult yank pop Yank from kill-ring: without history")));
    press(&mut editor, "C-g");
    let mut reordered = Editor::new(Buffer::new()).unwrap();
    for entry in ["code", ".code", "codex"] { reordered.kill_ring_mut().kill_new(entry); }
    press(&mut reordered, "M-y"); type_text(&mut reordered, "cod");
    assert_eq!(candidates(&reordered), rows(&case("consult yank pop Yank from kill-ring: with history")));
}

#[test]
fn repeated_generic_history_acceptance_moves_the_value_to_the_front() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    for (value, keys) in [("codex", "RET"), ("code", "C-n RET"), ("codex", "RET")] {
        completion(&mut editor, "Ruby read: ");
        type_text(&mut editor, value);
        press(&mut editor, keys);
    }
    completion(&mut editor, "Ruby read: ");
    type_text(&mut editor, "cod");
    assert_eq!(candidates(&editor), ["codex", "code", ".code"]);

    let mut distinct = Editor::new(Buffer::new()).unwrap();
    for (value, keys) in [("codex", "RET"), ("code", "C-n RET")] {
        completion(&mut distinct, "Ruby read: ");
        type_text(&mut distinct, value);
        press(&mut distinct, keys);
    }
    completion(&mut distinct, "Ruby read: ");
    type_text(&mut distinct, "cod");
    assert_eq!(candidates(&distinct), ["code", "codex", ".code"]);
}

#[test]
fn replays_yas_choice_and_insert_snippet_prompts() {
    let temp = tempdir().unwrap();
    let snippets = temp.path().join("snippets/fundamental-mode");
    fs::create_dir_all(&snippets).unwrap();
    for (file, key, name, body) in [("01-dot", "dot", ".code", "${1:`(yas/choose-value '(\".code\" \"code\" \"codex\"))`}"), ("02-code", "code", "code", ""), ("03-codex", "codex", "codex", "")] {
        fs::write(snippets.join(file), format!("# key: {key}\n# name: {name}\n# --\n{body}")).unwrap();
    }
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.set_current_mode_name("fundamental-mode");
    editor.eval_result(&format!("Editor.set_default(:snippets_config_dir, {:?}); Editor.set_default(:snippets_fallback_dir, {:?})", temp.path().join("snippets").display().to_string(), temp.path().join("none").display().to_string()), "vertico-sort.rb").unwrap();
    editor.insert_current_text("dot"); press(&mut editor, "S-<tab>"); type_text(&mut editor, "cod");
    assert_eq!(candidates(&editor), rows(&case("yas choice Choose: without history")));
    type_text(&mut editor, "ex"); press(&mut editor, "RET");
    editor.erase_current_buffer().unwrap(); editor.insert_current_text("dot"); press(&mut editor, "S-<tab>"); type_text(&mut editor, "cod");
    assert_eq!(candidates(&editor), rows(&case("yas choice Choose: with history")));
    press(&mut editor, "C-g");
    let mut inserted = Editor::new(Buffer::new()).unwrap();
    inserted.set_current_mode_name("fundamental-mode");
    inserted.eval_result(&format!("Editor.set_default(:snippets_config_dir, {:?}); Editor.set_default(:snippets_fallback_dir, {:?})", temp.path().join("snippets").display().to_string(), temp.path().join("none").display().to_string()), "vertico-sort.rb").unwrap();
    press(&mut inserted, "C-<tab>"); type_text(&mut inserted, "cod");
    assert_eq!(candidates(&inserted), rows(&case("yas insert snippet Choose a snippet: without history")));
    type_text(&mut inserted, "ex"); press(&mut inserted, "RET C-<tab>"); type_text(&mut inserted, "cod");
    assert_eq!(candidates(&inserted), rows(&case("yas insert snippet Choose a snippet: with history")));
}

#[test]
fn replays_consult_buffer_other_window_and_find_source_order() {
    let mut buffers = Editor::new(Buffer::new()).unwrap();
    for name in [".code", "code", "codex", "code"] { buffers.select_or_create_buffer(name); }
    press(&mut buffers, "C-x 4 b"); type_text(&mut buffers, "cod");
    assert_eq!(candidates(&buffers), rows(&case("consult buffer other window without history")));
    assert_eq!(candidates(&buffers), rows(&case("consult buffer other window with history")));
    press(&mut buffers, "C-g");

    let temp = tempdir().unwrap(); let root = temp.path().join("project");
    fs::create_dir_all(&root).unwrap();
    for name in [".code", "code", "codex"] { fs::write(root.join(name), "x").unwrap(); }
    assert!(std::process::Command::new("git").args(["init", "-q"]).arg(&root).status().unwrap().success());
    let mut find = Editor::new(Buffer::open(root.join("code")).unwrap()).unwrap();
    press(&mut find, "C-c f"); type_text(&mut find, "cod");
    assert_eq!(candidates(&find), rows(&case("consult find without history")));
    assert_eq!(candidates(&find), rows(&case("consult find with history")));
}

#[test]
fn consult_find_without_fd_omits_hidden_paths_like_consult_find_args() {
    // consult-find-args defaults to `find . -not ( -path */.[A-Za-z]* -prune )`; without fd
    // (as in the Nix build sandbox) the fallback must prune hidden paths the same way.
    let temp = tempdir().unwrap(); let root = temp.path().join("project"); let tools = temp.path().join("tools");
    fs::create_dir_all(root.join(".hidden")).unwrap(); fs::create_dir_all(&tools).unwrap();
    for name in [".code", "code", "codex", ".hidden/inside"] { fs::write(root.join(name), "x").unwrap(); }
    let find = std::env::split_paths(&std::env::var_os("PATH").unwrap()).map(|dir| dir.join("find")).find(|path| path.is_file()).unwrap();
    std::os::unix::fs::symlink(find, tools.join("find")).unwrap();
    let environment = vec![(std::ffi::OsString::from("PATH"), tools.into_os_string())];
    assert_eq!(omashu_emacs::project::consult_files_with_environment(&root, Some(&environment)).unwrap(), ["code", "codex"]);
}
