use std::{ffi::OsString, fs, path::{Path, PathBuf}, process::Command, sync::{Mutex, OnceLock}, thread, time::{Duration, Instant}};
use omashu_emacs::{buffer::Buffer, editor::Editor, keys::Key, process::{ProcessCompletion, ProcessManager}, sib};
use serde_json::Value;
use tempfile::tempdir;

fn lock() -> std::sync::MutexGuard<'static, ()> { static LOCK: OnceLock<Mutex<()>> = OnceLock::new(); LOCK.get_or_init(|| Mutex::new(())).lock().unwrap_or_else(|error| error.into_inner()) }
fn fixture() -> Value { serde_json::from_str(include_str!("../fixtures/sib-m15.json")).unwrap() }
fn press(editor: &mut Editor, keys: &str) { for key in keys.split_whitespace() { editor.handle_key(key.parse::<Key>().unwrap()); } }
fn make_executable(path: &Path) { #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap(); } }
fn wait(editor: &mut Editor) { let deadline = Instant::now() + Duration::from_secs(3); while Instant::now() < deadline { editor.poll_processes(); if editor.process_live_count() == 0 { return; } thread::sleep(Duration::from_millis(5)); } panic!("SiB did not finish: {}", editor.echo_message()); }

struct Setup { _temp: tempfile::TempDir, root: PathBuf, log: PathBuf, editor: Editor }
fn setup(input: &str) -> Setup {
    let temp = tempdir().unwrap(); let root = temp.path().join("project"); fs::create_dir(&root).unwrap(); fs::create_dir(root.join(".git")).unwrap();
    let path = root.join("example.rb"); fs::write(&path, input).unwrap(); let bin = temp.path().join("bin"); fs::create_dir(&bin).unwrap(); let executable = bin.join("seeing_is_believing"); fs::copy("tests/support/fake_sib", &executable).unwrap(); make_executable(&executable);
    let log = temp.path().join("sib.log"); let mut editor = Editor::new(Buffer::open(path).unwrap()).unwrap();
    editor.set_process_environment(vec![
        (OsString::from("PATH"), OsString::from(format!("{}:{}", bin.display(), std::env::var("PATH").unwrap()))),
        (OsString::from("FOO"), OsString::from("sib-env")),
        (OsString::from("FAKE_SIB_FIXTURE"), OsString::from(std::env::current_dir().unwrap().join("fixtures/sib-m15.json").display().to_string())),
        (OsString::from("FAKE_SIB_LOG"), OsString::from(log.display().to_string())),
    ]);
    editor.set_current_mode_name("ruby-mode"); Setup { _temp: temp, root, log, editor }
}

#[test]
fn spawn_with_input_delivers_stdin_captures_stderr_and_reports_nonzero_status() {
    let _guard = lock(); let mut manager = ProcessManager::new(); let mut command = Command::new("sh"); command.args(["-c", "read line; printf 'out:%s\\n' \"$line\"; printf 'err:%s' \"$line\" >&2; exit 7"]);
    manager.spawn_with_input(&mut command, 9, b"hello\n".to_vec()).unwrap(); let deadline = Instant::now() + Duration::from_secs(3); let mut lines = Vec::new(); let mut completions: Vec<ProcessCompletion> = Vec::new();
    while Instant::now() < deadline && completions.is_empty() { manager.drain_with_completion(|output| lines.push(output), |completion| completions.push(completion)); thread::sleep(Duration::from_millis(5)); }
    assert_eq!(lines.iter().map(|line| (&line.generation, &line.line)).collect::<Vec<_>>(), [( &9, &"out:hello".to_owned())]); assert_eq!(completions.len(), 1); assert_eq!(completions[0].status.code(), Some(7)); assert_eq!(completions[0].stderr, "err:hello");
}

#[test]
fn spawn_with_input_missing_program_keeps_existing_searching_error() {
    let _guard = lock(); let mut manager = ProcessManager::new(); let mut command = Command::new("missing-sib-m15-program");
    assert_eq!(manager.spawn_with_input(&mut command, 1, Vec::new()).unwrap_err(), "Searching for program: No such file or directory, missing-sib-m15-program");
}

#[test]
fn plain_spawn_still_streams_stdout_without_a_completion_event() {
    let _guard = lock(); let mut manager = ProcessManager::new(); let mut command = Command::new("sh"); command.args(["-c", "printf 'one\\ntwo\\n'; printf ignored >&2"]); manager.spawn(&mut command, 3).unwrap();
    let deadline = Instant::now() + Duration::from_secs(3); let mut lines = Vec::new(); let mut completions = 0; while Instant::now() < deadline { manager.drain_with_completion(|output| lines.push(output.line), |_| completions += 1); if lines.len() == 2 && manager.live_count() == 0 { break; } thread::sleep(Duration::from_millis(5)); }
    assert_eq!(lines, ["one", "two"]); assert_eq!(manager.live_count(), 0); assert_eq!(completions, 0);
}

#[test]
fn plain_spawn_legacy_drain_preserves_lines_and_tags() {
    let mut manager = ProcessManager::new(); let mut command = Command::new("sh"); command.args(["-c", "printf 'one\\r\\ntwo'; printf ignored >&2"]);
    let id = manager.spawn(&mut command, 37).unwrap(); let deadline = Instant::now() + Duration::from_secs(3); let mut lines = Vec::new();
    while Instant::now() < deadline { manager.drain(|output| lines.push(output)); if lines.len() == 2 && manager.live_count() == 0 { break; } thread::sleep(Duration::from_millis(5)); }
    assert_eq!(manager.live_count(), 0); assert_eq!(lines.iter().map(|output| (output.id, output.generation, output.line.as_str())).collect::<Vec<_>>(), [(id, 37, "one"), (id, 37, "two")]);
}

#[test]
fn alignment_covers_single_chunk_boundaries_multibyte_long_code_and_stale_values() {
    assert_eq!(sib::align_marks("a = 1 # => 1\n"), "a = 1 # => 1\n");
    assert_eq!(sib::align_marks("a # => 1\nlong = 2 # => 2\n"), "a        # => 1\nlong = 2 # => 2\n");
    assert_eq!(sib::align_marks("a # => 1\n\nbb # => 2\nlong = 3 # => 3\n"), "a # => 1\n\nbb       # => 2\nlong = 3 # => 3\n");
    assert_eq!(sib::align_marks("hé # => old\nword = 2 # => 2\n"), "hé       # => old\nword = 2 # => 2\n");
    assert_eq!(sib::align_marks("x = 1                 # => 1\nextraordinarily_long_name = 2 # => 2\n"), "x = 1                         # => 1\nextraordinarily_long_name = 2 # => 2\n");
}

#[test]
fn replay_every_recorded_xmpfilter_case_and_keep_output_lines_verbatim() {
    let _guard = lock(); for case_data in fixture()["cases"].as_array().unwrap() {
        let recorded = &case_data["xmpfilter_style"]; let input = recorded["stdin"].as_str().unwrap(); let expected = recorded["stdout"].as_str().unwrap(); let status = recorded["exit_status"].as_i64().unwrap(); let mut setup = setup(input); press(&mut setup.editor, "C-c C-c"); wait(&mut setup.editor);
        if status <= 1 { assert_eq!(setup.editor.buffer().contents(), sib::align_marks(expected), "{}", case_data["name"]); } else { assert_eq!(setup.editor.buffer().contents(), input, "{}", case_data["name"]); assert_eq!(setup.editor.echo_message(), recorded["stderr"].as_str().unwrap(), "{}", case_data["name"]); }
        let log: Value = serde_json::from_str(&fs::read_to_string(&setup.log).unwrap()).unwrap(); assert_eq!(log["cwd"], setup.root.display().to_string()); assert_eq!(log["FOO"], "sib-env"); assert_eq!(log["arguments"], serde_json::json!(["--xmpfilter-style", "--alignment-strategy", "chunk"]));
    } }

#[test]
fn hyper_semicolon_adds_or_realigns_mark_without_starting_sib_and_undoes_once() {
    let _guard = lock(); let mut setup = setup("short = 1 # => old\nmuch_longer_name = 22 # => old\nmid = 333\n"); setup.editor.goto_char("short = 1 # => old\nmuch_longer_name = 22 # => old\n".chars().count()).unwrap(); press(&mut setup.editor, "H-;");
    assert_eq!(setup.editor.buffer().contents(), "short = 1             # => old\nmuch_longer_name = 22 # => old\nmid = 333             # =>\n"); assert!(!setup.log.exists()); press(&mut setup.editor, "C-/"); assert_eq!(setup.editor.buffer().contents(), "short = 1 # => old\nmuch_longer_name = 22 # => old\nmid = 333\n");
    press(&mut setup.editor, "H-;"); assert_eq!(setup.editor.buffer().contents(), "short = 1             # => old\nmuch_longer_name = 22 # => old\nmid = 333             # =>\n"); press(&mut setup.editor, "H-;"); assert_eq!(setup.editor.buffer().contents(), "short = 1             # => old\nmuch_longer_name = 22 # => old\nmid = 333             # =>\n");
}

#[test]
fn input_process_completion_is_woken_and_polled_without_key_events() {
    let _guard = lock(); let mut setup = setup("1 + 2 # =>\n"); let executable = setup.root.parent().unwrap().join("bin/seeing_is_believing"); fs::write(&executable, "#!/bin/sh\nexec >&-\nsleep 0.2\nexit 3\n").unwrap(); make_executable(&executable);
    press(&mut setup.editor, "C-c C-c"); let deadline = setup.editor.next_deadline().expect("input process schedules idle polling"); assert!(deadline <= Instant::now() + Duration::from_millis(50));
    let timeout = Instant::now() + Duration::from_secs(2); while Instant::now() < timeout && setup.editor.process_live_count() > 0 { let due = setup.editor.next_deadline().expect("live input process keeps a deadline"); let now = Instant::now(); if due > now { thread::sleep(due.duration_since(now)); } setup.editor.tick(Instant::now()); setup.editor.poll_processes(); }
    assert_eq!(setup.editor.process_live_count(), 0);
}

#[test]
fn sib_result_is_discarded_when_the_buffer_changes_while_it_runs() {
    let _guard = lock(); let mut setup = setup("1 + 2 # =>\n"); let executable = setup.root.parent().unwrap().join("bin/seeing_is_believing"); fs::write(&executable, "#!/bin/sh\ncat >/dev/null\nsleep 0.2\nprintf '1 + 2 # => 3\\n'\n").unwrap(); make_executable(&executable);
    press(&mut setup.editor, "C-c C-c"); press(&mut setup.editor, "x"); let changed = setup.editor.buffer().contents(); wait(&mut setup.editor);
    assert_eq!(setup.editor.buffer().contents(), changed); assert_eq!(setup.editor.echo_message(), "Buffer changed while seeing_is_believing ran; result discarded");
}

#[test]
fn missing_gem_leaves_buffer_unchanged_with_sib_specific_message() {
    let _guard = lock(); let temp = tempdir().unwrap(); let path = temp.path().join("example.rb"); fs::write(&path, "1 + 2 # =>\n").unwrap(); let mut editor = Editor::new(Buffer::open(path).unwrap()).unwrap(); editor.set_process_environment(vec![(OsString::from("PATH"), OsString::from(temp.path()))]); editor.set_current_mode_name("ruby-ts-mode"); press(&mut editor, "C-c C-c"); assert_eq!(editor.buffer().contents(), "1 + 2 # =>\n"); assert_eq!(editor.echo_message(), "seeing_is_believing not found");
}
