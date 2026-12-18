#![cfg(unix)]

use std::{fs, io::Read, os::unix::{fs::{MetadataExt, PermissionsExt}, net::UnixListener}, process::{Command, Stdio}, sync::Arc, thread, time::Duration};

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::Key, server::{ensure_safe_directory, Server}};
use serde_json::Value;
use tempfile::tempdir;

fn drain_until(server: &mut Server, editor: &mut Editor, child: &mut std::process::Child) {
    for _ in 0..200 {
        server.drain(editor);
        if child.try_wait().unwrap().is_some() { return; }
        thread::sleep(Duration::from_millis(5));
    }
    panic!("client did not receive a server reply (current buffer: {})", editor.buffer().name());
}

fn client(runtime: &std::path::Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_omashu-emacs-client"));
    command.args(args).env("XDG_RUNTIME_DIR", runtime).stdout(Stdio::piped()).stderr(Stdio::piped());
    command
}

fn output(child: &mut std::process::Child) -> (i32, String, String) {
    let status = child.wait().unwrap().code().unwrap();
    let mut stdout = String::new(); child.stdout.take().unwrap().read_to_string(&mut stdout).unwrap();
    let mut stderr = String::new(); child.stderr.take().unwrap().read_to_string(&mut stderr).unwrap();
    (status, stdout, stderr)
}

fn expected<'a>(cases: &'a [Value], name: &str) -> &'a Value {
    cases.iter().find(|case| case["name"] == name).unwrap()
}

fn assert_client(case: &Value, actual: (i32, String, String)) {
    assert_eq!(actual.0, case["client"]["exit"].as_i64().unwrap() as i32, "{} exit", case["name"]);
    assert_eq!(actual.1, case["client"]["stdout"].as_str().unwrap(), "{} stdout", case["name"]);
    let expected = case["client"]["stderr"].as_str().unwrap()
        .replace("/nix/store/z1lriay0j8fl7icy1gaxm7msx132ka7y-emacs-pgtk-31.1/bin/emacsclient", "omashu-emacs-client");
    assert_eq!(actual.2, expected, "{} stderr", case["name"]);
}

fn assert_echo(case: &Value, editor: &Editor) {
    assert_eq!(editor.echo_message(), case["emacs"]["state"]["message"].as_str().unwrap(), "{} echo message", case["name"]);
    // `messages` is Emacs's intercepted global message history.  The editor exposes
    // only its current echo area, asserted above; it has no message-history equivalent.
}

fn assert_finished(case: &Value, editor: &Editor, file: &std::path::Path) {
    let state = &case["emacs"]["state"];
    let extra = &case["emacs"]["extra"];
    assert!(state["live"].is_null(), "{} fixture must omit liveness after killing", case["name"]);
    assert_eq!(state["killed"].as_bool(), Some(true), "{} fixture must describe a killed buffer", case["name"]);
    assert!(!editor.buffer_names().iter().any(|name| name == file.file_name().unwrap().to_str().unwrap()), "{} kills its server-created buffer", case["name"]);
    assert_eq!(editor.buffer().name(), state["current_buffer"].as_str().unwrap(), "{} current buffer", case["name"]);
    assert_echo(case, editor);
    assert_eq!(fs::read_to_string(file).unwrap(), extra["file_contents"].as_str().unwrap(), "{} saved contents", case["name"]);
    // `buffer`, `modified`, `buried`, `point`, `line`, and `column` are null for a
    // killed Emacs buffer, so the absence assertion above is their editor mapping.
    // `prompts` maps to the editor's visible minibuffer and is asserted before y/n.
}

#[test]
fn replay_server_fixture_through_real_server_and_client() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("../fixtures/server.json")).unwrap();
    let temp = tempdir().unwrap();
    let runtime = temp.path().join("runtime");
    let socket_dir = runtime.join("omashu-emacs");
    let mut server = Server::start_in(&socket_dir, Arc::new(|| {})).unwrap();
    let mut editor = Editor::new(Buffer::new()).unwrap();
    let file = |name: &str| { let path = temp.path().join(name); fs::write(&path, "one\ntwo\nthree\n").unwrap(); path };

    let no_wait = file("no-wait.txt");
    let mut child = client(&runtime, &["-n", no_wait.to_str().unwrap()]).spawn().unwrap(); drain_until(&mut server, &mut editor, &mut child);
    let open_no_wait = expected(&cases, "open-no-wait");
    assert_client(open_no_wait, output(&mut child));
    assert_eq!(editor.buffer().name(), open_no_wait["emacs"]["state"]["current_buffer"].as_str().unwrap());
    assert_eq!(editor.buffer().position(editor.buffer().point_char_index()).unwrap(), (0, 0));
    assert_echo(open_no_wait, &editor);
    let mut child = client(&runtime, &["-n", "+3:2", no_wait.to_str().unwrap()]).spawn().unwrap(); drain_until(&mut server, &mut editor, &mut child);
    let open_position = expected(&cases, "open-position");
    assert_client(open_position, output(&mut child));
    // A framed server calls server-switch-buffer, so -n displays the visited file.
    assert_eq!(editor.buffer().name(), open_position["emacs"]["state"]["current_buffer"].as_str().unwrap());
    assert_eq!(editor.buffer().position(editor.buffer().point_char_index()).unwrap(), (2, 1));
    assert_echo(open_position, &editor);
    editor.select_or_create_buffer("*scratch*");

    for (case_name, answer) in [("server-edit-unmodified", None), ("server-edit-modified-yes", Some("y")), ("server-edit-modified-no", Some("n")), ("new-buffer", None)] {
        let fixture_file = match case_name {
            "server-edit-unmodified" => "unmodified.txt",
            "server-edit-modified-yes" => "modified-yes.txt",
            "server-edit-modified-no" => "modified-no.txt",
            "new-buffer" => "new-buffer.txt",
            _ => unreachable!("static server fixture case"),
        };
        let path = temp.path().join(fixture_file);
        if case_name != "new-buffer" { fs::write(&path, "one\ntwo\nthree\n").unwrap(); }
        assert!(!path.exists() || case_name != "new-buffer", "the new-buffer recording must start without a file");
        let mut child = client(&runtime, &[path.to_str().unwrap()]).spawn().unwrap();
        for _ in 0..10 { server.drain(&mut editor); thread::sleep(Duration::from_millis(5)); }
        if case_name == "new-buffer" { assert!(!path.exists(), "opening a new server buffer must not pre-create its file"); }
        if answer.is_some() { editor.run_command_by_name("end-of-buffer").unwrap(); editor.insert_current_text("changed\n"); }
        editor.run_command_by_name("server-edit").unwrap();
        let case = expected(&cases, case_name);
        if let Some(answer) = answer {
            let recorded_prompt = case["emacs"]["extra"]["prompts"][0].as_str().unwrap().replace("<ROOT>", temp.path().to_str().unwrap());
            // The editor's YesOrNo minibuffer adds its standard " (y or n) " suffix;
            // the recorded `yes-or-no-p` replacement captures only Emacs's argument.
            assert!(editor.minibuffer().unwrap().display_prompt.starts_with(&recorded_prompt), "{case_name} save prompt");
            editor.handle_key(answer.parse::<Key>().unwrap());
        }
        drain_until(&mut server, &mut editor, &mut child);
        assert_client(case, output(&mut child));
        if case_name == "new-buffer" {
            assert!(case["emacs"]["state"]["killed"].as_bool().unwrap(), "fixture records that server-created buffers are killed");
            assert!(!editor.buffer_names().iter().any(|name| name == fixture_file));
            assert!(!path.exists(), "C-x # must not create an untouched new buffer's file");
            assert_echo(case, &editor);
        } else { assert_finished(case, &editor, &path); }
    }

    let first = file("two-first.txt"); let second = file("two-second.txt");
    fs::write(&first, "first\n").unwrap(); fs::write(&second, "second\n").unwrap();
    let mut first_child = client(&runtime, &[first.to_str().unwrap()]).spawn().unwrap();
    for _ in 0..10 { server.drain(&mut editor); thread::sleep(Duration::from_millis(5)); }
    let mut second_child = client(&runtime, &[second.to_str().unwrap()]).spawn().unwrap();
    for _ in 0..10 { server.drain(&mut editor); thread::sleep(Duration::from_millis(5)); }
    editor.select_or_create_buffer("two-first.txt");
    editor.run_command_by_name("server-edit").unwrap(); drain_until(&mut server, &mut editor, &mut first_child);
    let first_case = expected(&cases, "two-waiting-first");
    assert_client(first_case, output(&mut first_child));
    assert_eq!(editor.buffer().name(), first_case["emacs"]["extra"]["next_buffer"].as_str().unwrap());
    assert_eq!(fs::read_to_string(&first).unwrap(), first_case["emacs"]["extra"]["file_contents"].as_str().unwrap());
    // The first fixture's killed-buffer fields map to its absence from BufferList.
    assert!(!editor.buffer_names().iter().any(|name| name == "two-first.txt"));
    editor.run_command_by_name("server-edit").unwrap(); drain_until(&mut server, &mut editor, &mut second_child);
    let second_case = expected(&cases, "two-waiting-second");
    assert_client(second_case, output(&mut second_child));
    assert_finished(second_case, &editor, &second);

    let previsited = file("previsited.txt"); fs::write(&previsited, "previsited\n").unwrap(); editor.find_file(&previsited).unwrap(); editor.select_or_create_buffer("*scratch*");
    let mut child = client(&runtime, &[previsited.to_str().unwrap()]).spawn().unwrap();
    for _ in 0..10 { server.drain(&mut editor); thread::sleep(Duration::from_millis(5)); }
    editor.select_or_create_buffer("previsited.txt"); editor.run_command_by_name("server-edit").unwrap(); drain_until(&mut server, &mut editor, &mut child);
    let previsited_case = expected(&cases, "previsited-buffer");
    assert_client(previsited_case, output(&mut child));
    assert_eq!(editor.buffer().name(), previsited_case["emacs"]["state"]["current_buffer"].as_str().unwrap());
    assert!(editor.buffer_names().iter().any(|name| name == "previsited.txt"));
    assert_eq!(editor.buffer().point(), (0, 0));
    assert_echo(previsited_case, &editor);
    // Emacs's recorder names the stable symlink `wait-current.txt`; this test uses
    // its concrete target, so presence off the current buffer maps `buried: true`.
    // `killed`, `modified`, and point fields are null because the buffer remains live.
    assert_eq!(fs::read_to_string(&previsited).unwrap(), previsited_case["emacs"]["extra"]["file_contents"].as_str().unwrap());

    for (name, expression) in [("eval-number", "1 + 2"), ("eval-string", "\"s\""), ("eval-error", "raise 'boom'")] {
        let mut child = client(&runtime, &["-e", expression]).spawn().unwrap(); drain_until(&mut server, &mut editor, &mut child);
        assert_client(expected(&cases, name), output(&mut child));
    }
    let mut child = client(temp.path(), &["-e", "1 + 2"]).spawn().unwrap();
    assert_client(expected(&cases, "no-server"), output(&mut child));
}

#[cfg(unix)]
#[test]
fn client_path_aliases_release_the_already_visited_symlink_buffer() {
    use std::os::unix::fs::symlink;

    let temp = tempdir().unwrap();
    let runtime = temp.path().join("runtime");
    let socket_dir = runtime.join("omashu-emacs");
    let mut server = Server::start_in(&socket_dir, Arc::new(|| {})).unwrap();
    let directory = temp.path().join("files"); fs::create_dir(&directory).unwrap();
    let file = directory.join("visited.txt"); fs::write(&file, "visited\n").unwrap();
    let link = directory.join("visited-link.txt"); symlink("visited.txt", &link).unwrap();
    let mut editor = Editor::new(Buffer::new()).unwrap();
    // Ordinary find-file retains the symlink spelling, as its existing behavior promises.
    editor.find_file(&link).unwrap(); assert_eq!(editor.buffer().name(), "visited-link.txt");
    editor.select_or_create_buffer("*scratch*");

    let cwd = std::env::current_dir().unwrap();
    let relative = cwd.components().map(|_| "..").collect::<std::path::PathBuf>().join(file.strip_prefix("/").unwrap());
    let dotdot = directory.join("nested").join("..").join("visited.txt"); fs::create_dir(directory.join("nested")).unwrap();
    for spelling in [&relative, &dotdot, &link] {
        let mut child = client(&runtime, &[spelling.to_str().unwrap()]).spawn().unwrap();
        for _ in 0..10 { server.drain(&mut editor); thread::sleep(Duration::from_millis(5)); }
        assert_eq!(editor.buffer().name(), "visited-link.txt", "{spelling:?} must reuse the symlink-visited buffer");
        editor.run_command_by_name("server-edit").unwrap(); drain_until(&mut server, &mut editor, &mut child);
        assert_eq!(output(&mut child), (0, "Waiting for Emacs...\n".into(), String::new()));
        assert!(editor.buffer_names().iter().any(|name| name == "visited-link.txt"), "C-x # must not kill an already-visited buffer");
        editor.select_or_create_buffer("*scratch*");
    }
}

#[test]
fn safe_directory_is_created_private_and_rejects_group_access() {
    let temp = tempdir().unwrap(); let path = temp.path().join("runtime"); ensure_safe_directory(&path).unwrap();
    assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o700);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o770)).unwrap();
    assert!(ensure_safe_directory(&path).unwrap_err().contains("accessible by group or others"));
}

#[test]
fn foreign_owned_directory_is_refused() {
    if fs::metadata("/proc/self").unwrap().uid() != 0 { assert!(ensure_safe_directory(std::path::Path::new("/")).unwrap_err().contains("owned by another user")); }
}

#[test]
fn stale_socket_is_replaced_but_live_server_is_not_stolen() {
    let temp = tempdir().unwrap(); let path = temp.path().join("runtime"); ensure_safe_directory(&path).unwrap(); let socket = path.join("server");
    drop(UnixListener::bind(&socket).unwrap()); let first = Server::start_in(&path, Arc::new(|| {})).unwrap(); assert!(first.socket_path().exists());
    let error = match Server::start_in(&path, Arc::new(|| {})) { Ok(_) => panic!("second server must fail"), Err(error) => error };
    assert!(error.contains("already running"));
}
