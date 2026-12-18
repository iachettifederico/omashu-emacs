use std::{fs, path::Path, sync::{Mutex, OnceLock}, thread, time::{Duration, Instant}};
use omashu_emacs::{buffer::Buffer, editor::Editor, hover};

fn environment_lock() -> std::sync::MutexGuard<'static, ()> { static LOCK: OnceLock<Mutex<()>> = OnceLock::new(); LOCK.get_or_init(|| Mutex::new(())).lock().unwrap_or_else(|error| error.into_inner()) }

fn methods(log: &Path) -> Vec<String> { fs::read_to_string(log).unwrap_or_default().lines().filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok()).filter_map(|value| value["method"].as_str().map(str::to_owned)).collect() }
fn wait(editor: &mut Editor, predicate: impl Fn(&Editor) -> bool) { let deadline = Instant::now() + Duration::from_secs(3); while Instant::now() < deadline { editor.poll_processes(); if predicate(editor) { return; } thread::sleep(Duration::from_millis(5)); } panic!("hover condition was not met"); }
fn setup(text: &str) -> (tempfile::TempDir, std::path::PathBuf, Editor) {
    let directory = tempfile::tempdir().unwrap(); fs::create_dir(directory.path().join(".git")).unwrap(); let file = directory.path().join("example.rb"); fs::write(&file, "greet\n").unwrap(); let log = directory.path().join("lsp.log");
    unsafe { std::env::set_var("FAKE_LSP_LOG", &log); std::env::set_var("FAKE_LSP_HOVER", "1"); std::env::set_var("FAKE_LSP_HOVER_TEXT", text); std::env::remove_var("FAKE_LSP_SLOW_HOVER"); }
    let mut editor = Editor::new(Buffer::open(&file).unwrap()).unwrap(); editor.eval_result(&format!("Editor.setq_local(:lsp_server_command, [\"ruby\", \"{}\"])", std::env::current_dir().unwrap().join("tests/support/fake_lsp_server.rb").display()), "hover-test.rb").unwrap(); editor.set_current_mode_name("ruby-mode"); wait(&mut editor, |editor| editor.lsp_initialized()); (directory, log, editor)
}
fn help(editor: &mut Editor) { editor.handle_key("H-o".parse().unwrap()); editor.handle_key("h".parse().unwrap()); }

#[test]
fn red_point_movement_must_hide_an_existing_popup() {
    let _lock = environment_lock(); let (_directory, _log, mut editor) = setup("one line"); help(&mut editor); wait(&mut editor, |editor| editor.hover_popup().is_some());
    editor.goto_char(1).unwrap();
    assert!(editor.hover_popup().is_none(), "point movement hides the at-point child frame");
}

#[test]
fn hover_delay_hide_suppression_staleness_and_text_follow_the_recording() {
    let _lock = environment_lock(); let markdown = "```ruby\ndef greet(name)\nend\n```\n\nGreets *name*."; let (_directory, log, mut editor) = setup(markdown);
    editor.handle_key("<right>".parse().unwrap()); let due = editor.next_deadline().unwrap(); editor.tick(due - Duration::from_millis(1)); assert!(!methods(&log).iter().any(|method| method == "textDocument/hover")); editor.tick(due); wait(&mut editor, |_| methods(&log).iter().any(|method| method == "textDocument/hover")); wait(&mut editor, |editor| editor.hover_popup().is_some());
    assert_eq!(editor.hover_popup().unwrap().text, markdown); assert_eq!(hover::wrapped_rows(markdown, 12, 20), ["```ruby", "def greet(na", "me)", "end", "```", "", "Greets *name", "*."], "recorded Markdown text wraps without dropping fenced code or the paragraph");
    editor.handle_key("x".parse().unwrap()); assert!(editor.hover_popup().is_none(), "editing hides"); help(&mut editor); wait(&mut editor, |editor| editor.hover_popup().is_some()); editor.handle_key("C-g".parse().unwrap()); assert!(editor.hover_popup().is_none(), "C-g hides");
    unsafe { std::env::set_var("FAKE_LSP_SLOW_HOVER", "1"); } help(&mut editor); editor.goto_char(0).unwrap(); assert!(editor.hover_popup().is_none()); thread::sleep(Duration::from_millis(150)); editor.poll_processes(); assert!(editor.hover_popup().is_none(), "moved-point reply is stale and 0.5-second suppression keeps it hidden");
    editor.select_or_create_buffer("other"); assert!(editor.hover_popup().is_none(), "buffer switch hides");
}

#[test]
fn hover_dismissal_preserves_active_region_like_an_unmanaged_buffer() {
    let _lock = environment_lock(); let (_directory, _log, mut managed) = setup("one line"); let mut unmanaged = Editor::new(Buffer::new()).unwrap(); unmanaged.insert_current_text("greet\n");
    for editor in [&mut managed, &mut unmanaged] { editor.goto_char(0).unwrap(); editor.handle_key("C-SPC".parse().unwrap()); editor.handle_key("C-f".parse().unwrap()); }
    assert_eq!(managed.buffer().mark_char_index(), unmanaged.buffer().mark_char_index()); assert_eq!(managed.buffer().region_active(), unmanaged.buffer().region_active());
}

#[test]
fn one_line_and_unmanaged_or_non_ruby_buffers_behave_as_recorded() {
    let _lock = environment_lock(); let (_directory, log, mut editor) = setup("String#upcase → String"); help(&mut editor); wait(&mut editor, |editor| editor.hover_popup().is_some()); assert_eq!(editor.hover_popup().unwrap().text, "String#upcase → String");
    let before = methods(&log).iter().filter(|method| method.as_str() == "textDocument/hover").count(); editor.set_current_mode_name("text-mode"); help(&mut editor); thread::sleep(Duration::from_millis(30)); editor.poll_processes(); assert_eq!(methods(&log).iter().filter(|method| method.as_str() == "textDocument/hover").count(), before, "non-Ruby is not hovered");
    let mut unmanaged = Editor::new(Buffer::new()).unwrap(); help(&mut unmanaged); assert!(unmanaged.hover_popup().is_none());
}
