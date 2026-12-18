use std::{fs, path::{Path, PathBuf}, sync::{Mutex, OnceLock}, thread, time::{Duration, Instant}};

fn environment_lock() -> std::sync::MutexGuard<'static, ()> { static LOCK: OnceLock<Mutex<()>> = OnceLock::new(); LOCK.get_or_init(|| Mutex::new(())).lock().unwrap() }

use omashu_emacs::{buffer::Buffer, editor::Editor};
use tempfile::tempdir;

fn fake(root: &Path, json: &str, slow: bool, blocked: bool) -> PathBuf {
    static ORIGINAL_PATH: OnceLock<String> = OnceLock::new();
    let original_path = ORIGINAL_PATH.get_or_init(|| std::env::var("PATH").unwrap());
    let bin = root.join("bin"); fs::create_dir(&bin).unwrap();
    let executable = bin.join("direnv");
    fs::copy("tests/support/fake_direnv", &executable).unwrap();
    #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; fs::set_permissions(&executable, fs::Permissions::from_mode(0o755)).unwrap(); }
    let json_path = root.join("env.json"); fs::write(&json_path, json).unwrap();
    let log = root.join("calls");
    unsafe { std::env::set_var("FAKE_DIRENV_JSON", &json_path); std::env::set_var("FAKE_DIRENV_LOG", &log); std::env::set_var("FAKE_DIRENV_BLOCKED", if blocked { "1" } else { "0" }); std::env::set_var("FAKE_DIRENV_SLEEP", if slow { "0.2" } else { "" }); std::env::set_var("PATH", format!("{}:{original_path}", bin.display())); }
    log
}
fn wait(editor: &mut Editor) { let deadline = Instant::now() + Duration::from_secs(3); while Instant::now() < deadline { editor.poll_processes(); if editor.direnv_lighter() != " envrc[none*]" { return; } thread::sleep(Duration::from_millis(5)); } panic!("direnv did not finish"); }
fn project(root: &Path, name: &str) -> PathBuf { let project = root.join(name); fs::create_dir(&project).unwrap(); fs::write(project.join(".envrc"), "export FOO=bar\n").unwrap(); let file = project.join("a.rb"); fs::write(&file, "x\n").unwrap(); file }

#[test]
fn async_cache_mtime_and_buffer_environment() {
    let _lock = environment_lock();
    let temp = tempdir().unwrap(); let file = project(temp.path(), "project"); let log = fake(temp.path(), r#"{"FOO":"bar"}"#, true, false);
    let mut editor = Editor::new(Buffer::open(&file).unwrap()).unwrap();
    assert_eq!(editor.direnv_lighter(), " envrc[none*]");
    let started = Instant::now(); editor.handle_key("a".parse().unwrap()); assert!(started.elapsed() < Duration::from_millis(50));
    wait(&mut editor); assert_eq!(editor.direnv_lighter(), " envrc[on]"); assert_eq!(editor.process_environment_value("FOO"), Some("bar".into()));
    editor.find_file(file.with_file_name("b.rb")).unwrap(); wait(&mut editor);
    assert_eq!(fs::read_to_string(&log).unwrap().lines().filter(|line| *line == "export json").count(), 1);
    thread::sleep(Duration::from_millis(15)); fs::write(file.parent().unwrap().join(".envrc"), "export FOO=changed\n").unwrap(); editor.reload_direnv(); wait(&mut editor);
    assert_eq!(fs::read_to_string(&log).unwrap().lines().filter(|line| *line == "export json").count(), 2);
    let outside = temp.path().join("outside.rb"); fs::write(&outside, "x").unwrap(); editor.find_file(&outside).unwrap(); assert_eq!(editor.direnv_lighter(), " envrc[none]"); assert_eq!(editor.process_environment_value("FOO"), None);
}

#[test]
fn process_environment_is_resolved_by_spawn_directory_and_mode_line_shows_lighter() {
    let _lock = environment_lock();
    let temp = tempdir().unwrap();
    let file_a = project(temp.path(), "a");
    let file_b = project(temp.path(), "b");
    let _log = fake(temp.path(), r#"{"FOO":"a"}"#, false, false);
    let mut editor = Editor::new(Buffer::open(&file_a).unwrap()).unwrap();
    wait(&mut editor);
    assert_eq!(editor.process_environment_for(file_a.parent().unwrap()).iter().find_map(|(key, value)| (key == "FOO").then(|| value.to_string_lossy().into_owned())), Some("a".into()));

    fs::write(temp.path().join("env.json"), r#"{"FOO":"b"}"#).unwrap();
    editor.find_file(&file_b).unwrap();
    wait(&mut editor);
    editor.find_file(&file_a).unwrap();
    assert_eq!(editor.process_environment_for(file_b.parent().unwrap()).iter().find_map(|(key, value)| (key == "FOO").then(|| value.to_string_lossy().into_owned())), Some("b".into()));

    let outside = temp.path().join("outside.rb"); fs::write(&outside, "x\n").unwrap();
    assert_eq!(editor.process_environment_for(outside.parent().unwrap()).iter().find_map(|(key, value)| (key == "FOO").then(|| value.to_string_lossy().into_owned())), None);
    let bottom = omashu_emacs::render::bottom_area_layout(24, "", None);
    assert!(omashu_emacs::render::layout_frame_windows(80, 24, &bottom, editor.render_window_inputs(80, 24)).windows[0].rows.last().unwrap().contains("envrc[on]"));
    editor.find_file(&outside).unwrap();
    assert!(omashu_emacs::render::layout_frame_windows(80, 24, &bottom, editor.render_window_inputs(80, 24)).windows[0].rows.last().unwrap().contains("envrc[none]"));
}

#[test]
fn blocked_and_missing_direnv_match_recording() {
    let _lock = environment_lock();
    let temp = tempdir().unwrap(); let file = project(temp.path(), "blocked"); let _log = fake(temp.path(), r#"{"FOO":"bar"}"#, false, true);
    let mut editor = Editor::new(Buffer::open(&file).unwrap()).unwrap(); wait(&mut editor);
    assert_eq!(editor.direnv_lighter(), " envrc[denied]"); assert_eq!(editor.echo_message(), "direnv: denied");
    let bottom = omashu_emacs::render::bottom_area_layout(24, "", None);
    assert!(omashu_emacs::render::layout_frame_windows(80, 24, &bottom, editor.render_window_inputs(80, 24)).windows[0].rows.last().unwrap().contains("envrc[denied]"));
    unsafe { std::env::set_var("FAKE_DIRENV_BLOCKED", "0"); }
    editor.allow_direnv(); wait(&mut editor);
    assert_eq!(editor.direnv_lighter(), " envrc[on]");
    assert!(omashu_emacs::render::layout_frame_windows(80, 24, &bottom, editor.render_window_inputs(80, 24)).windows[0].rows.last().unwrap().contains("envrc[on]"));
    assert!(fs::read_to_string(_log).unwrap().lines().any(|line| line.starts_with("allow ")));
    unsafe { std::env::set_var("PATH", "/no-such-dir"); }
    editor.reload_direnv(); wait(&mut editor);
    assert_eq!(editor.direnv_lighter(), " envrc[none]"); assert_eq!(editor.echo_message(), "direnv: direnv executable not found");
}
