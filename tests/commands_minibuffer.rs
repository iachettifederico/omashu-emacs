use std::{fs, str::FromStr};

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::{Key, KeyBase}};
use tempfile::tempdir;

fn key(notation: &str) -> Key { Key::from_str(notation).unwrap() }
fn press(editor: &mut Editor, keys: &str) { for key_name in keys.split(' ') { editor.handle_key(key(key_name)); } }
fn type_text(editor: &mut Editor, text: &str) { for ch in text.chars() { editor.handle_key(Key::named(KeyBase::Char(ch))); } }
/// M14: C-x b is consult-buffer (tests/consult_m14.rs); these cases cover the switch-to-buffer command itself.
fn switch_to_buffer_prompt(editor: &mut Editor) { press(editor, "M-x"); type_text(editor, "switch-to-buffer"); press(editor, "RET"); }
fn file_editor(path: &std::path::Path) -> Editor { Editor::new(Buffer::open(path).unwrap()).unwrap() }

#[test]
fn mx_runs_builtin_and_ruby_commands() {
    // Baseline: every built-in and runtime Ruby command a fresh editor lists in M-x.
    let mut fresh = Editor::new(Buffer::new()).unwrap();
    press(&mut fresh, "M-x");
    let baseline: usize = fresh.minibuffer().unwrap().display_prompt.split_whitespace().next().unwrap().parse().unwrap();
    assert!(baseline > Editor::builtin_command_names().len(), "runtime Ruby commands are listed in M-x");
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.eval("Editor.command(:ruby_command) { Editor.insert('ruby') }", "test.rb");
    assert_eq!(editor.echo_message(), "");
    press(&mut editor, "M-x");
    let view = editor.minibuffer().unwrap();
    let count = baseline + 1; // plus the test-defined ruby_command
    assert_eq!(view.display_prompt, format!("{count:<4} M-x ")); // ivy-count-format "%-4d "
    type_text(&mut editor, "ruby_command");
    assert_eq!(editor.minibuffer().unwrap().candidates[0].text, "ruby_command");
    press(&mut editor, "RET");
    assert_eq!(editor.buffer().line_text(0).as_deref(), Some("ruby"));
    press(&mut editor, "M-x");
    type_text(&mut editor, "newline");
    press(&mut editor, "RET");
    assert_eq!(editor.buffer().line_count(), 2);
}

#[test]
fn find_file_completes_navigates_and_reuses_buffers() {
    let directory = tempdir().unwrap();
    fs::write(directory.path().join("alpha.txt"), "alpha").unwrap();
    fs::create_dir(directory.path().join("dir")).unwrap();
    fs::write(directory.path().join("dir/inside.txt"), "inside").unwrap();
    let current = directory.path().join("current.txt");
    fs::write(&current, "current").unwrap();
    let mut editor = file_editor(&current);

    press(&mut editor, "C-x C-f");
    let view = editor.minibuffer().unwrap();
    assert_eq!(view.display_prompt, format!("3    Find file: {}/", directory.path().display()));
    assert_eq!(view.candidates.iter().map(|line| line.text.as_str()).collect::<Vec<_>>(), vec!["dir/", "alpha.txt", "current.txt"]);
    type_text(&mut editor, "alpha");
    press(&mut editor, "RET");
    assert_eq!(editor.buffer().line_text(0).as_deref(), Some("alpha"));
    press(&mut editor, "C-x C-f");
    type_text(&mut editor, "alpha.txt");
    press(&mut editor, "RET");
    assert_eq!(editor.buffer_names().iter().filter(|name| name.as_str() == "alpha.txt").count(), 1);

    press(&mut editor, "C-x C-f");
    type_text(&mut editor, "dir");
    press(&mut editor, "RET");
    assert_eq!(editor.minibuffer().unwrap().display_prompt, format!("1    Find file: {}/dir/", directory.path().display()));
    press(&mut editor, "DEL");
    assert_eq!(editor.minibuffer().unwrap().display_prompt, format!("3    Find file: {}/", directory.path().display()));

    type_text(&mut editor, "new.txt");
    press(&mut editor, "RET");
    assert_eq!(editor.buffer().file_path(), Some(directory.path().join("new.txt").as_path()));
    assert!(!directory.path().join("new.txt").exists());
}

#[test]
fn switch_to_buffer_uses_other_as_default_and_creates_named_buffers() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.find_file("other.txt").unwrap();
    assert!(editor.switch_to_buffer("*scratch*"));
    switch_to_buffer_prompt(&mut editor);
    let view = editor.minibuffer().unwrap();
    assert_eq!(view.display_prompt, "3    Switch to buffer (default other.txt): ");
    assert_eq!(view.candidates.iter().map(|line| line.text.as_str()).collect::<Vec<_>>(), vec!["*scratch*", "other.txt", "*Messages*"]);
    assert!(view.candidates[1].selected);
    press(&mut editor, "RET");
    assert_eq!(editor.buffer().name(), "other.txt");
    switch_to_buffer_prompt(&mut editor);
    type_text(&mut editor, "new buffer");
    press(&mut editor, "RET");
    assert_eq!(editor.buffer().name(), "new buffer");
    assert!(editor.buffer().file_path().is_none());
}

#[test]
fn quit_resumed_ruby_errors_are_echoed_after_keyboard_quit() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.eval("Editor.command(:fail_after_read) { begin; Editor.read_string('Value: '); rescue Editor::Quit; end; raise 'boom' }\nEditor.bind('C-c f', :fail_after_read)", "test.rb");
    press(&mut editor, "C-c f C-g");
    assert_eq!(editor.echo_message(), "RuntimeError: boom");
}

// Parent fixes after independent verification (L12).

#[test]
fn find_file_tab_enters_unique_directory() {
    let directory = tempdir().unwrap();
    fs::create_dir(directory.path().join("dir")).unwrap();
    fs::write(directory.path().join("dir/inside.txt"), "inside").unwrap();
    let current = directory.path().join("current.txt");
    fs::write(&current, "current").unwrap();
    let mut editor = file_editor(&current);

    press(&mut editor, "C-x C-f");
    type_text(&mut editor, "dir");
    press(&mut editor, "TAB");

    let view = editor.minibuffer().unwrap();
    assert_eq!(view.display_prompt, format!("1    Find file: {}/dir/", directory.path().display()));
    assert_eq!(
        view.candidates.iter().map(|line| line.text.as_str()).collect::<Vec<_>>(),
        vec!["inside.txt"]
    );
    assert!(view.candidates[0].selected);
    assert_eq!(fs::read_to_string(current).unwrap(), "current");
}

#[test]
fn completing_read_tab_completes_without_finishing() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.eval(
        "Editor.command(:pick) { Editor.insert(Editor.completing_read(\"Pick: \", [\"describe-function\", \"dir/\"])) }\nEditor.bind(\"C-c p\", :pick)",
        "init.rb",
    );
    press(&mut editor, "C-c p");
    type_text(&mut editor, "di");
    press(&mut editor, "TAB");
    assert_eq!(editor.minibuffer().unwrap().display_prompt, "1    Pick: dir/", "a unique dir/ candidate in plain completion is only completed");
}

#[test]
fn abbreviates_home_directory_like_emacs() {
    use omashu_emacs::editor::abbreviate_home;
    assert_eq!(abbreviate_home("/home/me/code/x", Some("/home/me")), "~/code/x");
    assert_eq!(abbreviate_home("/home/me", Some("/home/me")), "~");
    assert_eq!(abbreviate_home("/home/meow/x", Some("/home/me")), "/home/meow/x", "only whole path components");
    assert_eq!(abbreviate_home("/tmp/x", Some("/home/me")), "/tmp/x");
    assert_eq!(abbreviate_home("/tmp/x", None), "/tmp/x");
}

#[test]
fn counter_format_is_configurable_from_ruby() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.eval("Editor.counter_format = \"(%d/%d) \"", "init.rb");
    assert_eq!(editor.echo_message(), "", "setting the format raises no error");
    switch_to_buffer_prompt(&mut editor);
    let prompt = editor.minibuffer().unwrap().display_prompt;
    assert!(prompt.starts_with("(2/"), "C-x b starts on index 1, so the counter shows 2/N: {prompt}");
}

// L14 (user screenshot): choosing ./ and ../ produced "/tmp/x/./../../" in the prompt.
#[test]
fn find_file_resolves_dot_and_dotdot_like_emacs() {
    let directory = tempdir().unwrap();
    fs::create_dir(directory.path().join("dir")).unwrap();
    let inner = directory.path().join("dir/inner.txt");
    fs::write(&inner, "inner").unwrap();
    let mut editor = file_editor(&inner);

    press(&mut editor, "C-x C-f");
    let start = editor.minibuffer().unwrap().display_prompt;
    assert!(start.ends_with(&format!("Find file: {}/dir/", directory.path().display())), "{start}");

    type_text(&mut editor, "../");
    press(&mut editor, "RET");
    let up = editor.minibuffer().unwrap().display_prompt;
    assert!(up.ends_with(&format!("Find file: {}/", directory.path().display())), "../ goes to the parent: {up}");

    // dired-m7 L22 (user): "when I search for a file and I try to open `.` it should open the
    // directory in dired" - ivy finishes with the directory, which find-file opens in dired.
    type_text(&mut editor, "./");
    press(&mut editor, "RET");
    assert!(editor.minibuffer().is_none(), "./ finishes the prompt");
    assert_eq!(editor.buffer().mode_name(), "dired-mode");
    assert!(editor.buffer().contents().contains("dir"), "{}", editor.buffer().contents());
    assert!(!editor.buffer().contents().contains("/./") && !editor.buffer().contents().contains("/../"));
}

#[test]
fn find_file_dot_is_the_initial_selection_and_opens_dired() {
    let directory = tempdir().unwrap();
    let file = directory.path().join("file.txt");
    fs::write(&file, "x").unwrap();
    let mut editor = file_editor(&file);
    press(&mut editor, "C-x C-f");
    type_text(&mut editor, "./");
    press(&mut editor, "RET"); // Explicit ./ retains the existing dired behavior.
    assert_eq!(editor.buffer().mode_name(), "dired-mode");
    assert!(editor.buffer().contents().contains("file.txt"));
}

#[test]
fn find_file_dotdot_at_root_stays_at_root() {
    use omashu_emacs::editor::normalize_directory;
    use std::path::Path;
    assert_eq!(normalize_directory(Path::new("/tmp/a/./../../../././dev")), Path::new("/dev"));
    assert_eq!(normalize_directory(Path::new("/../..")), Path::new("/"));
    assert_eq!(normalize_directory(Path::new("/tmp/a/b/..")), Path::new("/tmp/a"));
}
