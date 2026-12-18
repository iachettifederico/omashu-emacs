//! Parent (navigation-m6 L7): without `rg` on PATH, H-g reports an error in the echo area instead of
//! panicking, and editing keeps working. Own test binary: it changes PATH for the whole process.

use std::fs;

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::{Key, KeyBase}};

#[test]
fn missing_ripgrep_is_an_echo_area_error() {
    let project = tempfile::tempdir().unwrap();
    fs::create_dir(project.path().join(".git")).unwrap();
    let file = project.path().join("a.txt");
    fs::write(&file, "needle\n").unwrap();
    let empty_path = tempfile::tempdir().unwrap();
    // SAFETY: this test binary has a single test, so no other thread reads the environment.
    unsafe { std::env::set_var("PATH", empty_path.path()) };

    let mut editor = Editor::new(Buffer::open(&file).unwrap()).unwrap();
    editor.handle_key("H-g".parse().unwrap());
    for character in "needle".chars() {
        editor.handle_key(Key::named(KeyBase::Char(character)));
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while editor.echo_message().is_empty() && std::time::Instant::now() < deadline {
        editor.poll_processes();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let message = editor.echo_message();
    assert!(message.contains("rg"), "expected an error naming rg, got {message:?}");
    assert_eq!(editor.process_live_count(), 0);
    editor.handle_key("C-g".parse().unwrap());
    editor.handle_key(Key::named(KeyBase::Char('x')));
    assert!(editor.buffer().line_text(0).unwrap().starts_with('x'), "editing keeps working");
}
