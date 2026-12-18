mod support;

use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command, str::FromStr};

use omashu_emacs::{buffer::Buffer, clipboard::InMemoryClipboard, editor::Editor, keys::{Key, KeyBase}};
use serde_json::Value;

fn press(editor: &mut Editor, keys: &str) { for key in keys.split(' ') { editor.handle_key(Key::from_str(key).unwrap()); } }
fn type_text(editor: &mut Editor, text: &str) { for character in text.chars() { editor.handle_key(Key::named(if character == '\n' { KeyBase::Return } else { KeyBase::Char(character) })); } }
fn fixture() -> Vec<Value> { serde_json::from_str(include_str!("../fixtures/file-commands.json")).unwrap() }
fn normalized(value: &str, root: &Path) -> String { value.replace("<ROOT>", &root.display().to_string()) }
fn git(root: &Path, arguments: &[&str]) -> String {
    let output = Command::new("git").arg("-C").arg(root).args(arguments).output().unwrap();
    assert!(output.status.success(), "git {:?}: {}", arguments, String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).unwrap()
}

fn setup(case: &Value, root: &Path) -> Option<std::path::PathBuf> {
    let name = case["name"].as_str().unwrap();
    let (file, mode) = match name {
        "delete confirmed" => (Some("delete.txt"), 0o644), "delete declined" => (Some("keep.txt"), 0o644),
        "rename untracked file" => (Some("untracked.txt"), 0o644), "rename git tracked file" => (Some("tracked.txt"), 0o644),
        "rename into another directory" | "rename refuses existing destination" => (Some("source.txt"), 0o644),
        "copy full path from file buffer" => (Some("path.txt"), 0o644), "copy file name from file buffer" => (Some("name.txt"), 0o644),
        "chmod relative user execute" => (Some("mode-u-x.txt"), 0o644), "chmod absolute numeric" => (Some("mode-644.txt"), 0o600),
        "chmod relative group other remove write" => (Some("mode-go-w.txt"), 0o666), _ => (None, 0),
    };
    fs::create_dir_all(root.join("other")).unwrap();
    if matches!(name, "copy full path from non-file buffer" | "copy file name from non-file buffer") { fs::create_dir(root.join("working")).unwrap(); }
    if name == "rename refuses existing destination" { fs::write(root.join("existing.txt"), "destination\n").unwrap(); }
    if let Some(file) = file { let path = root.join(file); fs::write(&path, "contents\n").unwrap(); fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap(); }
    git(root, &["init", "-q"]); git(root, &["config", "user.name", "Recorder"]); git(root, &["config", "user.email", "recorder@example.invalid"]);
    if name == "rename git tracked file" { git(root, &["add", "tracked.txt"]); git(root, &["commit", "-qm", "fixture"]); }
    file.map(|file| root.join(file))
}

fn answer(editor: &mut Editor, value: &str) { if matches!(value, "y" | "n") { press(editor, value); } else { for _ in 0..128 { press(editor, "DEL"); } type_text(editor, value); press(editor, "RET"); } }
fn files(root: &Path, directory: &Path, output: &mut Vec<String>) {
    for entry in fs::read_dir(directory).unwrap() { let entry = entry.unwrap(); let path = entry.path(); if path.file_name().unwrap() == ".git" { continue; }
        if path.is_dir() { files(root, &path, output); } else { output.push(path.strip_prefix(root).unwrap().to_string_lossy().into_owned()); } }
}

#[test]
fn replays_every_file_command_recording_through_hyper_d() {
    let cases = fixture();
    assert_eq!(cases.len(), 14);
    for case in &cases {
        let root = tempfile::tempdir().unwrap();
        let path = setup(case, root.path());
        let clipboard = InMemoryClipboard::new();
        let buffer = path.as_ref().map_or_else(Buffer::new, |path| Buffer::open(path).unwrap());
        let mut editor = Editor::with_clipboard(buffer, Box::new(clipboard.clone())).unwrap();
        if path.is_none() { let name = case["buffer_name"].as_str().unwrap(); editor.select_or_create_buffer(name); if case["name"].as_str().unwrap().contains("path") { editor.set_current_default_directory(root.path().join("working")); } }
        let command = match case["name"].as_str().unwrap() { name if name.starts_with("delete") => "d", name if name.starts_with("rename") => "r", name if name.starts_with("copy full") => "p", name if name.starts_with("copy file") => "n", _ => "m" };
        press(&mut editor, &format!("H-D {command}"));
        for prompt in case["prompts"].as_array().unwrap() {
            let expected = normalized(prompt.as_str().unwrap(), root.path());
            let actual = editor.minibuffer().expect("recorded prompt must open").display_prompt;
            assert!(actual.contains(&expected), "{}: expected prompt {expected:?}, got {actual:?}", case["name"]);
            let reply = match (case["name"].as_str().unwrap(), prompt.as_str().unwrap()) {
                ("delete confirmed", _) => "y", ("delete declined", _) => "n", ("rename refuses existing destination", prompt) if prompt.starts_with("Rename") => "existing.txt",
                ("rename refuses existing destination", _) => "n", ("rename untracked file", _) => "untracked-renamed.txt", ("rename git tracked file", _) => "tracked-renamed.txt",
                ("rename into another directory", _) => "other/moved.txt", ("chmod relative user execute", _) => "u+x", ("chmod absolute numeric", _) => "644", ("chmod relative group other remove write", _) => "go-w", _ => unreachable!(),
            };
            answer(&mut editor, reply);
        }
        let divergent_octal = case.get("name").and_then(Value::as_str) == Some("chmod absolute numeric");
        let expected_error = (!divergent_octal).then(|| case["error"].as_str().map(|value| normalized(value, root.path()))).flatten();
        assert_eq!(editor.last_command_error(), expected_error, "{} error", case["name"]);
        let expected_message = if let Some(error) = &expected_error { error.clone() } else if divergent_octal { format!("Changed mode to 644 for {}", root.path().join("mode-644.txt").display()) } else { case["messages"].as_array().unwrap().last().and_then(Value::as_str).map(|value| normalized(value, root.path())).unwrap_or_default() };
        assert_eq!(editor.echo_message(), expected_message, "{} message", case["name"]);
        let expected_kill = case["kill"].as_str().map(|value| normalized(value, root.path()));
        assert_eq!(editor.kill_ring().latest(), expected_kill.as_deref(), "{} kill ring", case["name"]);
        assert_eq!(clipboard.text().as_deref(), expected_kill.as_deref(), "{} clipboard", case["name"]);
        let expected_files: Vec<_> = case["files"].as_array().unwrap().iter().map(|value| value.as_str().unwrap()).collect();
        let mut actual_files = Vec::new(); files(root.path(), root.path(), &mut actual_files); actual_files.sort();
        assert_eq!(actual_files, expected_files, "{} files", case["name"]);
        let expected_modes: Vec<_> = if divergent_octal {
            vec![("mode-644.txt", "0644")]
        } else {
            case["modes"].as_array().unwrap().iter().map(|mode| (mode["path"].as_str().unwrap(), mode["mode"].as_str().unwrap())).collect()
        };
        for (path, mode) in expected_modes { assert_eq!(format!("{:04o}", fs::metadata(root.path().join(path)).unwrap().permissions().mode() & 0o777), mode, "{} mode {path}", case["name"]); }
        let expected_killed = case["buffer_killed"].as_bool().unwrap_or(false);
        let expected_name = case["buffer_name"].as_str();
        assert_eq!(editor.buffer_names().iter().any(|name| Some(name.as_str()) == expected_name), !expected_killed, "{} buffer_killed", case["name"]);
        if let Some(expected_name) = expected_name { assert_eq!(editor.buffer().name(), expected_name, "{} buffer name", case["name"]); if let Some(relative) = expected_files.iter().find(|path| Path::new(path).file_name().and_then(|name| name.to_str()) == Some(expected_name)) { let visited = root.path().join(relative); assert_eq!(editor.buffer().file_path(), Some(visited.as_path()), "{} visited file", case["name"]); } }
        assert_eq!(git(root.path(), &["status", "--short"]), case["git_status"].as_str().unwrap(), "{} git status", case["name"]);
    }
}

#[test]
fn chmod_accepts_user_approved_octal_755() {
    let root = tempfile::tempdir().unwrap(); let path = root.path().join("mode.txt");
    fs::write(&path, "contents\n").unwrap(); fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    let mut editor = Editor::new(Buffer::open(&path).unwrap()).unwrap();
    press(&mut editor, "H-D m"); answer(&mut editor, "755");
    assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o755);
    assert_eq!(editor.echo_message(), format!("Changed mode to 755 for {}", path.display()));
}

#[test]
fn user_errors_raised_before_any_prompt_echo_without_the_class_name() {
    let mut editor = omashu_emacs::editor::Editor::new(omashu_emacs::buffer::Buffer::new()).unwrap();
    editor.eval("Editor.command(:fail_plainly) { raise Editor::UserError, 'Plain failure' }\nEditor.bind('C-c f', :fail_plainly)", "test.rb");
    for name in ["C-c", "f"] { editor.handle_key(std::str::FromStr::from_str(name).unwrap()); }
    assert_eq!(editor.echo_message(), "Plain failure");
}
