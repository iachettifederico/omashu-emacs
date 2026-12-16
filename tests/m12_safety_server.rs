#![cfg(unix)]

use std::{fs, io::{BufRead, BufReader, Write}, os::unix::{fs::{symlink, PermissionsExt}, net::{UnixListener, UnixStream}}, process::{Command, Stdio}, sync::Arc, thread, time::Duration};

use my_emacs::{buffer::Buffer, editor::Editor, server::{ensure_safe_directory, Server}};
use serde_json::Value;
use tempfile::tempdir;

fn client(runtime: &std::path::Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_my-emacs-client"));
    command.args(args).env("XDG_RUNTIME_DIR", runtime).stdout(Stdio::piped()).stderr(Stdio::piped());
    command
}

#[test]
fn safe_directory_refuses_symlink_and_creates_private_directory() {
    let temp = tempdir().unwrap();
    let private = temp.path().join("private"); fs::create_dir(&private).unwrap();
    let link = temp.path().join("runtime-link"); symlink(&private, &link).unwrap();
    assert!(ensure_safe_directory(&link).unwrap_err().contains("symlink"));

    let created = temp.path().join("created"); ensure_safe_directory(&created).unwrap();
    assert_eq!(fs::metadata(&created).unwrap().permissions().mode() & 0o777, 0o700);
}

#[test]
fn regular_file_at_socket_path_is_untouched() {
    let temp = tempdir().unwrap(); let runtime = temp.path().join("runtime"); ensure_safe_directory(&runtime).unwrap();
    let socket = runtime.join("server"); fs::write(&socket, "KEEP").unwrap();
    assert!(Server::start_in(&runtime, Arc::new(|| {})).is_err());
    assert_eq!(fs::read(&socket).unwrap(), b"KEEP");
}

#[test]
fn oversized_request_gets_error_and_server_keeps_serving() {
    let temp = tempdir().unwrap(); let runtime = temp.path().join("runtime");
    let mut server = Server::start_in(&runtime, Arc::new(|| {})).unwrap();
    let socket = runtime.join("server");
    let writer = thread::spawn({ let socket = socket.clone(); move || {
        let mut stream = UnixStream::connect(socket).unwrap();
        let _ = stream.write_all(&vec![b'x'; 8 * 1024 * 1024]);
        stream.shutdown(std::net::Shutdown::Write).unwrap();
        let mut reply = String::new(); BufReader::new(stream).read_line(&mut reply).unwrap(); reply
    }});
    let reply = writer.join().unwrap();
    assert_eq!(serde_json::from_str::<Value>(&reply).unwrap()["ok"], false);
    assert!(serde_json::from_str::<Value>(&reply).unwrap()["error"].as_str().unwrap().contains("too large"));

    let mut stream = UnixStream::connect(&socket).unwrap(); stream.write_all(b"{\"command\":\"eval\",\"code\":\"1 + 2\"}\n").unwrap();
    for _ in 0..100 { server.drain(&mut Editor::new(Buffer::new()).unwrap()); thread::sleep(Duration::from_millis(2)); }
    let mut reply = String::new(); BufReader::new(stream).read_line(&mut reply).unwrap();
    assert_eq!(serde_json::from_str::<Value>(&reply).unwrap()["ok"], true);
}

#[test]
fn client_rejects_eval_with_position_or_file_arguments() {
    let position = client(tempdir().unwrap().path(), &["-e", "1 + 2", "+1"] ).output().unwrap();
    assert!(!position.status.success()); assert!(String::from_utf8_lossy(&position.stderr).contains("-e cannot be combined with file arguments or positions"));
    let file = client(tempdir().unwrap().path(), &["-e", "1 + 2", "file.rb"] ).output().unwrap();
    assert!(!file.status.success()); assert!(String::from_utf8_lossy(&file.stderr).contains("-e cannot be combined with file arguments or positions"));
}

#[test]
fn client_sends_file_paths_absolute_to_its_working_directory() {
    let temp = tempdir().unwrap(); let runtime = temp.path().join("runtime"); let socket_dir = runtime.join("my-emacs"); fs::create_dir_all(&socket_dir).unwrap();
    let socket = socket_dir.join("server"); let listener = UnixListener::bind(&socket).unwrap(); let cwd = temp.path().join("client-cwd"); fs::create_dir(&cwd).unwrap();
    let receiver = thread::spawn(move || { let (stream, _) = listener.accept().unwrap(); let mut line = String::new(); let mut reader = BufReader::new(stream); reader.read_line(&mut line).unwrap(); let mut stream = reader.into_inner(); stream.write_all(b"{\"ok\":true,\"result\":\"\"}\n").unwrap(); serde_json::from_str::<Value>(&line).unwrap() });
    let output = client(&runtime, &["-n", "relative.rb"]).current_dir(&cwd).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(receiver.join().unwrap()["file"], cwd.join("relative.rb").to_string_lossy().as_ref());
}
