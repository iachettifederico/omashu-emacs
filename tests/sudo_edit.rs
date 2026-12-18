use std::{fs, path::{Path, PathBuf}, str::FromStr, sync::Mutex};

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::{Key, KeyBase}};
use tempfile::tempdir;

static ENV_LOCK: Mutex<()> = Mutex::new(());
const PASSWORD: &str = "correct-horse-battery-staple";

fn press(editor: &mut Editor, keys: &str) {
    for key in keys.split_whitespace() { editor.handle_key(Key::from_str(key).expect("valid test key")); }
}
fn type_text(editor: &mut Editor, text: &str) {
    for character in text.chars() { editor.handle_key(Key::named(KeyBase::Char(character))); }
}
fn helper() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/sudo_helper.sh") }

/// Installs the non-privileged helper and its private per-test log.
fn sudo_editor(path: &Path, _log: &Path) -> Editor {
    let mut editor = Editor::new(Buffer::open(path).expect("open fixture")).expect("editor");
    editor.eval(&format!("Editor.sudo_command = ['sh', {}]", ruby_string(&helper())), "sudo-test.rb");
    editor
}
fn ruby_string(path: &Path) -> String { format!("'{}'", path.display().to_string().replace('\\', "\\\\").replace('\'', "\\'")) }
fn open_as_sudo(editor: &mut Editor, password: &str) {
    editor.run_command_by_name("sudo-edit").expect("sudo-edit command");
    type_text(editor, password);
    press(editor, "RET");
}

#[test]
fn sudo_edit_opens_a_sudo_backed_buffer_without_exposing_the_password() {
    let _environment = ENV_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let root = tempdir().unwrap();
    let path = root.path().join("protected.conf");
    let log = root.path().join("helper.log");
    fs::write(&path, "locked=true\n").unwrap();
    unsafe { std::env::set_var("SUDO_EDIT_LOG", &log); std::env::set_var("SUDO_EDIT_PASSWORD", PASSWORD); }
    let mut editor = sudo_editor(&path, &log);

    open_as_sudo(&mut editor, PASSWORD);

    assert_eq!(editor.buffer().name(), "protected.conf");
    assert_eq!(editor.buffer().file_path(), Some(Path::new(&format!("/sudo:root@localhost:{}", path.display()))));
    assert_eq!(editor.buffer().contents(), "locked=true\n");
    assert!(!log.exists() || !fs::read_to_string(&log).unwrap().contains(PASSWORD));
}

#[test]
fn sudo_edit_saves_through_the_helper_with_password_only_on_stdin() {
    let _environment = ENV_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let root = tempdir().unwrap();
    let path = root.path().join("protected.conf");
    let log = root.path().join("helper.log");
    fs::write(&path, "before\n").unwrap();
    unsafe { std::env::set_var("SUDO_EDIT_LOG", &log); std::env::set_var("SUDO_EDIT_PASSWORD", PASSWORD); }
    let mut editor = sudo_editor(&path, &log);
    open_as_sudo(&mut editor, PASSWORD);
    press(&mut editor, "M->");
    type_text(&mut editor, "after\n");

    press(&mut editor, "C-x C-s");
    type_text(&mut editor, PASSWORD);
    press(&mut editor, "RET");

    // The helper caches the credential after the open, as sudo does; a save that
    // prepended the password to tee's input would write it into the file.
    assert_eq!(fs::read_to_string(&path).unwrap(), "before\nafter");
    let argv = fs::read_to_string(&log).unwrap();
    assert!(argv.lines().any(|line| line == format!("-n cat {}", path.display())), "{argv}");
    assert!(argv.lines().any(|line| line == format!("-n tee {}", path.display())), "{argv}");
    assert!(argv.lines().filter(|line| line.ends_with("-v")).all(|line| line.starts_with("-k ")), "validation ignores a cached credential: {argv}");
    assert!(!argv.contains(PASSWORD));
}

#[test]
fn save_and_quit_prompts_then_saves_sudo_buffer_without_buffer_save() {
    let _environment = ENV_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let root = tempdir().unwrap();
    let path = root.path().join("protected.conf");
    let log = root.path().join("helper.log");
    fs::write(&path, "before\n").unwrap();
    unsafe { std::env::set_var("SUDO_EDIT_LOG", &log); std::env::set_var("SUDO_EDIT_PASSWORD", PASSWORD); }
    let mut editor = sudo_editor(&path, &log);
    open_as_sudo(&mut editor, PASSWORD);
    press(&mut editor, "M->");
    type_text(&mut editor, "after\n");

    press(&mut editor, "C-x C-c y");
    assert_eq!(editor.minibuffer().unwrap().display_prompt, "Password: ");
    assert_eq!(fs::read_to_string(&path).unwrap(), "before\n");
    type_text(&mut editor, PASSWORD);
    press(&mut editor, "RET");

    assert_eq!(fs::read_to_string(&path).unwrap(), "before\nafter");
    assert!(editor.should_quit());
}

#[test]
fn sudo_edit_rejects_a_wrong_password_without_leaking_or_writing() {
    let _environment = ENV_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let root = tempdir().unwrap();
    let path = root.path().join("protected.conf");
    let log = root.path().join("helper.log");
    fs::write(&path, "before\n").unwrap();
    unsafe { std::env::set_var("SUDO_EDIT_LOG", &log); std::env::set_var("SUDO_EDIT_PASSWORD", PASSWORD); }
    let mut editor = sudo_editor(&path, &log);

    open_as_sudo(&mut editor, "wrong-password");

    assert_eq!(fs::read_to_string(&path).unwrap(), "before\n");
    assert!(!editor.echo_message().contains("wrong-password"));
    assert!(editor.last_command_error().unwrap_or_default().contains("sudo"));
}

#[test]
fn sudo_reopen_keeps_the_selected_buffer_unique_name() {
    let _environment = ENV_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let root = tempdir().unwrap();
    let first = root.path().join("a/config");
    let second = root.path().join("b/config");
    fs::create_dir_all(first.parent().unwrap()).unwrap();
    fs::create_dir_all(second.parent().unwrap()).unwrap();
    fs::write(&first, "a").unwrap();
    fs::write(&second, "b").unwrap();
    unsafe { std::env::set_var("SUDO_EDIT_PASSWORD", PASSWORD); }
    let mut editor = sudo_editor(&first, &root.path().join("helper.log"));
    editor.find_file(&second).unwrap();
    assert_eq!(editor.buffer().name(), "config<2>");
    open_as_sudo(&mut editor, PASSWORD);
    assert_eq!(editor.buffer().name(), "config<2>");
    assert!(editor.buffer_names().iter().any(|name| name == "config"));
}

#[test]
fn sudo_password_minibuffer_masks_input_and_quits_with_control_g() {
    let _environment = ENV_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let root = tempdir().unwrap();
    let path = root.path().join("protected.conf");
    let log = root.path().join("helper.log");
    fs::write(&path, "before\n").unwrap();
    unsafe { std::env::set_var("SUDO_EDIT_LOG", &log); std::env::set_var("SUDO_EDIT_PASSWORD", PASSWORD); }
    let mut editor = sudo_editor(&path, &log);

    editor.run_command_by_name("sudo-edit").unwrap();
    type_text(&mut editor, PASSWORD);
    let view = editor.minibuffer().expect("password prompt");
    assert!(!view.display_prompt.contains(PASSWORD));
    assert!(view.display_prompt.ends_with(&"*".repeat(PASSWORD.chars().count())));
    press(&mut editor, "C-g");

    assert!(editor.minibuffer().is_none());
    assert_eq!(editor.buffer().file_path(), Some(path.as_path()));
    assert_eq!(fs::read_to_string(&path).unwrap(), "before\n");
}
