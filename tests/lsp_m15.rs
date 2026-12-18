use std::{fs, path::Path, sync::{Mutex, OnceLock}, thread, time::{Duration, Instant}};

fn environment_lock() -> std::sync::MutexGuard<'static, ()> { static LOCK: OnceLock<Mutex<()>> = OnceLock::new(); LOCK.get_or_init(|| Mutex::new(())).lock().unwrap_or_else(|error| error.into_inner()) }

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::{Key, KeyBase}};
use tempfile::tempdir;

fn wait(editor: &mut Editor, log: &Path, predicate: impl Fn(&[serde_json::Value]) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        editor.poll_processes();
        let logged = messages(log);
        if predicate(&logged) { return; }
        thread::sleep(Duration::from_millis(5));
    }
    panic!("LSP condition was not met; log: {:?}", fs::read_to_string(log));
}
fn messages(log: &Path) -> Vec<serde_json::Value> { fs::read_to_string(log).unwrap_or_default().lines().map(|line| serde_json::from_str(line).unwrap()).collect() }
fn wait_editor(editor: &mut Editor, predicate: impl Fn(&Editor) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline { editor.poll_processes(); if predicate(editor) { return; } thread::sleep(Duration::from_millis(5)); }
    panic!("LSP editor condition was not met");
}
fn methods(log: &Path) -> Vec<String> { messages(log).iter().filter_map(|message| message["method"].as_str().map(str::to_owned)).collect() }
fn press(editor: &mut Editor, keys: &str) { for key in keys.split_whitespace() { editor.handle_key(key.parse().unwrap()); } }
fn type_text(editor: &mut Editor, text: &str) { for character in text.chars() { editor.handle_key(Key::named(KeyBase::Char(character))); } }
fn setup(sync: u8, requests: bool, crash: bool) -> (tempfile::TempDir, std::path::PathBuf, Editor) {
    let directory = tempdir().unwrap(); fs::create_dir(directory.path().join(".git")).unwrap();
    let path = directory.path().join("example.rb"); fs::write(&path, "é😀x\n").unwrap(); let log = directory.path().join("lsp.log");
    unsafe { std::env::set_var("FAKE_LSP_LOG", &log); std::env::set_var("FAKE_LSP_SYNC", sync.to_string()); std::env::set_var("FAKE_LSP_REQUESTS", if requests { "1" } else { "0" }); std::env::set_var("FAKE_LSP_CRASH", if crash { "1" } else { "0" }); }
    let mut editor = Editor::new(Buffer::open(&path).unwrap()).unwrap();
    editor.eval_result(&format!("Editor.setq_local(:lsp_server_command, [\"ruby\", \"{}\"])", std::env::current_dir().unwrap().join("tests/support/fake_lsp_server.rb").display()), "lsp-test.rb").unwrap();
    editor.set_current_mode_name("ruby-mode"); (directory, log, editor)
}

#[test]
fn ruby_lsp_initializes_opens_incrementally_changes_and_normal_save_notifies() {
    let _lock = environment_lock(); let (directory, log, mut editor) = setup(2, false, false);
    wait(&mut editor, &log, |logged| logged.iter().any(|message| message["method"] == "textDocument/didOpen"));
    let initialize = messages(&log).into_iter().find(|message| message["method"] == "initialize").unwrap();
    assert_eq!(initialize["params"]["rootUri"], format!("file://{}", directory.path().display()));
    assert_eq!(initialize["params"]["capabilities"]["general"]["positionEncodings"][0], "utf-16");
    editor.goto_char(3).unwrap(); editor.handle_key("z".parse().unwrap());
    wait(&mut editor, &log, |logged| logged.iter().any(|message| message["method"] == "textDocument/didChange"));
    editor.handle_key("C-x".parse().unwrap()); editor.handle_key("C-s".parse().unwrap());
    wait(&mut editor, &log, |logged| logged.iter().any(|message| message["method"] == "textDocument/didSave"));
    let changed = messages(&log).into_iter().find(|message| message["method"] == "textDocument/didChange").unwrap();
    assert_eq!(changed["params"]["contentChanges"][0]["range"]["start"]["character"], 4);
}

#[test]
fn full_sync_server_receives_full_text_and_project_buffers_share_one_server() {
    let _lock = environment_lock(); let (directory, log, mut editor) = setup(1, false, false);
    wait(&mut editor, &log, |logged| logged.iter().any(|message| message["method"] == "textDocument/didOpen"));
    let second = directory.path().join("second.rb"); fs::write(&second, "two\n").unwrap();
    editor.find_file(&second).unwrap();
    editor.eval_result(&format!("Editor.setq_local(:lsp_server_command, [\"ruby\", \"{}\"])", std::env::current_dir().unwrap().join("tests/support/fake_lsp_server.rb").display()), "lsp-test.rb").unwrap();
    editor.set_current_mode_name("ruby-mode");
    wait(&mut editor, &log, |logged| logged.iter().filter(|message| message["method"] == "textDocument/didOpen").count() == 2);
    editor.handle_key("x".parse().unwrap()); wait(&mut editor, &log, |logged| logged.iter().any(|message| message["method"] == "textDocument/didChange"));
    let changed = messages(&log).into_iter().find(|message| message["method"] == "textDocument/didChange").unwrap();
    assert!(changed["params"]["contentChanges"][0].get("range").is_none());
    assert_eq!(methods(&log).iter().filter(|method| method.as_str() == "initialize").count(), 1);
}

#[test]
fn server_requests_are_answered_progress_is_ignored_and_crash_is_reported_once() {
    let _lock = environment_lock(); let (_directory, log, mut editor) = setup(2, true, false);
    wait(&mut editor, &log, |logged| logged.iter().any(|message| message["id"] == 71 && message.get("result") == Some(&serde_json::Value::Null)) && logged.iter().any(|message| message["id"] == 72 && message["result"] == serde_json::json!([])));
    assert_eq!(editor.echo_message(), "");
    drop(editor);
    let (_directory, log, mut editor) = setup(2, false, true);
    wait(&mut editor, &log, |logged| logged.iter().any(|message| message["method"] == "textDocument/didOpen"));
    let deadline = Instant::now() + Duration::from_secs(3); while Instant::now() < deadline { editor.poll_processes(); if editor.echo_message().contains("LSP server crashed") { break; } thread::sleep(Duration::from_millis(5)); }
    let first = editor.echo_message(); for _ in 0..10 { editor.poll_processes(); }
    assert!(first.contains("LSP server crashed")); assert_eq!(editor.echo_message(), first);
}

#[test]
fn managed_buffers_get_formatting_and_completion_before_and_after_initialization() {
    let _lock = environment_lock();
    unsafe { std::env::set_var("FAKE_LSP_FORMATTING", "1"); std::env::set_var("FAKE_LSP_COMPLETION", "1"); std::env::set_var("FAKE_LSP_INITIALIZE_DELAY", "0.1"); }
    let (directory, log, mut editor) = setup(2, false, false);
    let before = directory.path().join("before.rb"); fs::write(&before, "before\n").unwrap();
    editor.find_file(&before).unwrap();
    editor.eval_result(&format!("Editor.setq_local(:lsp_server_command, [\"ruby\", \"{}\"])", std::env::current_dir().unwrap().join("tests/support/fake_lsp_server.rb").display()), "lsp-test.rb").unwrap();
    editor.set_current_mode_name("ruby-mode");
    assert!(editor.switch_to_buffer("example.rb"), "initialization completes while another managed buffer is selected");
    wait(&mut editor, &log, |logged| logged.iter().filter(|message| message["method"] == "textDocument/didOpen").count() == 2);
    assert!(editor.switch_to_buffer("before.rb")); editor.handle_key("H-=".parse().unwrap());
    wait(&mut editor, &log, |logged| logged.iter().any(|message| message["method"] == "textDocument/formatting" && message["params"]["textDocument"]["uri"] == format!("file://{}", before.display())));
    type_text(&mut editor, "em"); editor.tick(editor.next_deadline().unwrap());
    wait(&mut editor, &log, |logged| logged.iter().any(|message| message["method"] == "textDocument/completion" && message["params"]["textDocument"]["uri"] == format!("file://{}", before.display())));

    let after = directory.path().join("after.rb"); fs::write(&after, "after\n").unwrap(); editor.find_file(&after).unwrap();
    editor.eval_result(&format!("Editor.setq_local(:lsp_server_command, [\"ruby\", \"{}\"])", std::env::current_dir().unwrap().join("tests/support/fake_lsp_server.rb").display()), "lsp-test.rb").unwrap(); editor.set_current_mode_name("ruby-mode");
    wait(&mut editor, &log, |logged| logged.iter().any(|message| message["method"] == "textDocument/didOpen" && message["params"]["textDocument"]["uri"] == format!("file://{}", after.display())));
    editor.handle_key("H-=".parse().unwrap());
    wait(&mut editor, &log, |logged| logged.iter().any(|message| message["method"] == "textDocument/formatting" && message["params"]["textDocument"]["uri"] == format!("file://{}", after.display())));
}

#[test]
fn lsp_inherits_the_project_direnv_environment() {
    let _lock = environment_lock(); let directory = tempdir().unwrap(); fs::create_dir(directory.path().join(".git")).unwrap();
    let path = directory.path().join("example.rb"); fs::write(&path, "x\n").unwrap(); fs::write(directory.path().join(".envrc"), "export FOO=lsp\n").unwrap();
    let bin = directory.path().join("bin"); fs::create_dir(&bin).unwrap(); let direnv = bin.join("direnv"); fs::copy("tests/support/fake_direnv", &direnv).unwrap();
    #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; fs::set_permissions(&direnv, fs::Permissions::from_mode(0o755)).unwrap(); }
    let environment = directory.path().join("env.json"); fs::write(&environment, r#"{"FOO":"lsp"}"#).unwrap(); let log = directory.path().join("lsp.log");
    unsafe { std::env::set_var("FAKE_DIRENV_JSON", &environment); std::env::set_var("FAKE_DIRENV_LOG", directory.path().join("direnv.log")); std::env::set_var("FAKE_LSP_LOG", &log); std::env::set_var("FAKE_LSP_SYNC", "2"); std::env::set_var("FAKE_LSP_CRASH", "0"); std::env::set_var("PATH", format!("{}:{}", bin.display(), std::env::var("PATH").unwrap())); }
    let mut editor = Editor::new(Buffer::open(&path).unwrap()).unwrap();
    wait_editor(&mut editor, |editor| editor.process_environment_value("FOO") == Some("lsp".into()));
    editor.eval_result(&format!("Editor.setq_local(:lsp_server_command, [\"ruby\", \"{}\"])", std::env::current_dir().unwrap().join("tests/support/fake_lsp_server.rb").display()), "lsp-test.rb").unwrap(); editor.set_current_mode_name("ruby-mode");
    wait(&mut editor, &log, |logged| logged.iter().any(|message| message["event"] == "env"));
    assert!(messages(&log).iter().any(|message| message["event"] == "env" && message["FOO"] == "lsp"));
}

#[test]
fn wgrep_save_notifies_lsp_and_killing_buffers_closes_then_stops_the_server() {
    let _lock = environment_lock(); let (directory, log, mut editor) = setup(2, false, false);
    wait(&mut editor, &log, |logged| logged.iter().any(|message| message["method"] == "textDocument/didOpen"));
    editor.goto_char(4).unwrap(); for _ in 0..4 { press(&mut editor, "DEL"); } type_text(&mut editor, "needle\n"); editor.handle_key("C-x".parse().unwrap()); editor.handle_key("C-s".parse().unwrap());
    wait(&mut editor, &log, |logged| logged.iter().any(|message| message["method"] == "textDocument/didSave"));
    press(&mut editor, "C-c r"); type_text(&mut editor, "needle");
    let deadline = Instant::now() + Duration::from_secs(3); while Instant::now() < deadline { editor.poll_processes(); if editor.minibuffer().is_some_and(|view| !view.candidates.is_empty()) { break; } thread::sleep(Duration::from_millis(5)); }
    press(&mut editor, "C-. E C-c C-e C-< C-n C-n C-a C-e"); for _ in 0..6 { press(&mut editor, "DEL"); } type_text(&mut editor, "changed"); press(&mut editor, "C-c C-c");
    wait(&mut editor, &log, |logged| logged.iter().filter(|message| message["method"] == "textDocument/didSave" && message["params"]["textDocument"]["uri"] == format!("file://{}", directory.path().join("example.rb").display())).count() == 2);
    assert!(editor.switch_to_buffer("example.rb")); assert!(editor.kill_current_buffer());
    wait(&mut editor, &log, |logged| logged.iter().any(|message| message["method"] == "textDocument/didClose") && logged.iter().any(|message| message["method"] == "shutdown") && logged.iter().any(|message| message["method"] == "exit"));
}

#[test]
fn lsp_framing_handles_partial_and_multiple_utf8_messages() {
    use omashu_emacs::lsp::{decode_frames, encode_message};
    let first = encode_message(&serde_json::json!({"jsonrpc":"2.0","method":"one","params":"é"})); let second = encode_message(&serde_json::json!({"jsonrpc":"2.0","method":"two"}));
    let mut bytes = first[..7].to_vec(); assert!(decode_frames(&mut bytes).unwrap().is_empty()); bytes.extend_from_slice(&first[7..]); bytes.extend_from_slice(&second);
    assert_eq!(decode_frames(&mut bytes).unwrap().iter().map(|value| value["method"].as_str().unwrap()).collect::<Vec<_>>(), ["one", "two"]);
}

#[test]
fn lsp_completion_replaces_buffer_words_applies_utf16_text_edits_and_drops_stale_results() {
    let _lock = environment_lock();
    unsafe { std::env::set_var("FAKE_LSP_COMPLETION", "1"); std::env::set_var("FAKE_LSP_SLOW_COMPLETION", "0"); }
    let (_directory, log, mut editor) = setup(2, false, false);
    wait(&mut editor, &log, |logged| logged.iter().any(|message| message["method"] == "textDocument/didOpen"));
    editor.goto_char(0).unwrap();
    editor.handle_key(Key::named(omashu_emacs::keys::KeyBase::Char('e'))); editor.handle_key(Key::named(omashu_emacs::keys::KeyBase::Char('m')));
    editor.tick(editor.next_deadline().unwrap());
    wait(&mut editor, &log, |logged| logged.iter().any(|message| message["method"] == "textDocument/completion"));
    wait_editor(&mut editor, |editor| editor.corfu_popup().is_some());
    assert_eq!(editor.corfu_popup().unwrap().candidates, ["emoji"], "the LSP source filters and replaces buffer words");
    editor.handle_key("RET".parse().unwrap());
    assert_eq!(editor.buffer().contents(), "emé😀éclair\n", "the UTF-16 textEdit replaces x after multibyte text");

    unsafe { std::env::set_var("FAKE_LSP_SLOW_COMPLETION", "1"); }
    editor.handle_key(Key::named(omashu_emacs::keys::KeyBase::Char('e'))); editor.tick(editor.next_deadline().unwrap());
    wait(&mut editor, &log, |logged| logged.iter().filter(|message| message["method"] == "textDocument/completion").count() == 2);
    editor.handle_key(Key::named(omashu_emacs::keys::KeyBase::Char('x')));
    let deadline = Instant::now() + Duration::from_millis(250); while Instant::now() < deadline { editor.poll_processes(); thread::sleep(Duration::from_millis(5)); }
    assert!(editor.corfu_popup().is_none(), "a response from before an edit is ignored");
}

#[test]
fn lsp_formatting_uses_the_format_chain_and_keeps_errors_non_destructive() {
    let _lock = environment_lock();
    unsafe { std::env::set_var("FAKE_LSP_FORMATTING", "1"); std::env::set_var("FAKE_LSP_FORMAT_ERROR", "0"); }
    let (_directory, log, mut editor) = setup(2, false, false);
    wait(&mut editor, &log, |logged| logged.iter().any(|message| message["method"] == "textDocument/didOpen"));
    editor.goto_char(4).unwrap(); editor.handle_key("H-=".parse().unwrap());
    wait(&mut editor, &log, |logged| logged.iter().any(|message| message["method"] == "textDocument/formatting"));
    wait_editor(&mut editor, |editor| editor.buffer().contents().starts_with("# formatted\n"));
    assert_eq!(editor.buffer().point_char_index(), "# formatted\né😀x\n".chars().count(), "point stays on the same text after an earlier edit");

    drop(editor);
    unsafe { std::env::set_var("FAKE_LSP_FORMAT_ERROR", "1"); }
    let (_directory, error_log, mut editor) = setup(2, false, false);
    wait(&mut editor, &error_log, |logged| logged.iter().any(|message| message["method"] == "textDocument/didOpen"));
    let before = editor.buffer().contents(); editor.handle_key("H-=".parse().unwrap());
    wait(&mut editor, &error_log, |logged| logged.iter().any(|message| message["method"] == "textDocument/formatting"));
    wait_editor(&mut editor, |editor| editor.echo_message().contains("format failed"));
    assert_eq!(editor.buffer().contents(), before);
}

#[test]
#[ignore = "requires the user's installed LiveTyping checkout and fixture"]
fn real_livetyping_smoke() {
    let fixture = &std::path::PathBuf::from(std::env::var("HOME").unwrap()).join("ai/live_typing_lsp_fixture");
    let directory = tempdir().unwrap(); let copied = directory.path().join("fixture");
    std::process::Command::new("cp").args(["-a", fixture.to_str().unwrap(), copied.to_str().unwrap()]).status().unwrap();
    let file = copied.join("spec/example_spec.rb"); assert!(file.is_file(), "fixture Ruby file is present");
    let mut editor = Editor::new(Buffer::open(file).unwrap()).unwrap(); editor.set_current_mode_name("ruby-mode");
    let deadline = Instant::now() + Duration::from_secs(10); while Instant::now() < deadline { editor.poll_processes(); if editor.lsp_initialized() { editor.quit_lsp(); return; } thread::sleep(Duration::from_millis(20)); }
    panic!("LiveTyping did not initialize: {}", editor.echo_message());
}
