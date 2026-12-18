use std::str::FromStr;

use omashu_emacs::{
    buffer::Buffer,
    clipboard::{Clipboard, InMemoryClipboard},
    editor::Editor,
    keys::Key,
};

fn press(editor: &mut Editor, keys: &str) {
    for key in keys.split_whitespace() { editor.handle_key(Key::from_str(key).unwrap()); }
}

fn editor_with(clipboard: InMemoryClipboard) -> Editor {
    Editor::with_clipboard(Buffer::new(), Box::new(clipboard)).unwrap()
}

#[test]
fn newest_kills_sync_and_external_clipboard_yanks_without_duplicates() {
    let mut clipboard = InMemoryClipboard::new();
    let mut editor = editor_with(clipboard.clone());
    for key in "one two".chars() { editor.handle_key(Key::named(omashu_emacs::keys::KeyBase::Char(key))); }
    press(&mut editor, "C-a C-SPC C-f C-f C-f C-w");
    assert_eq!(clipboard.text(), Some("one".into()));

    clipboard.set_text("external").unwrap();
    press(&mut editor, "C-y");
    assert_eq!(editor.buffer().contents(), "external two");
    assert_eq!(editor.kill_ring().latest(), Some("external"));
    press(&mut editor, "C-y");
    assert_eq!(editor.kill_ring().len(), 2, "our last received text is not duplicated");
}

#[test]
fn append_kills_sync_the_combined_entry() {
    let clipboard = InMemoryClipboard::new();
    let mut editor = editor_with(clipboard.clone());
    for key in "one\ntwo\nthree".chars() {
        editor.handle_key(Key::named(if key == '\n' { omashu_emacs::keys::KeyBase::Return } else { omashu_emacs::keys::KeyBase::Char(key) }));
    }
    press(&mut editor, "C-p C-p C-a C-f C-f C-f C-k C-k");
    assert_eq!(editor.kill_ring().latest(), Some("\ntwo"));
    assert_eq!(clipboard.text(), Some("\ntwo".into()));
}

struct FailingClipboard;
impl Clipboard for FailingClipboard {
    fn get_text(&mut self) -> Result<String, String> { Err("read failed".into()) }
    fn set_text(&mut self, _: &str) -> Result<(), String> { Err("write failed".into()) }
}

#[test]
fn clipboard_errors_do_not_stop_internal_kill_ring_editing() {
    let mut editor = Editor::with_clipboard(Buffer::new(), Box::new(FailingClipboard)).unwrap();
    for key in "text".chars() { editor.handle_key(Key::named(omashu_emacs::keys::KeyBase::Char(key))); }
    press(&mut editor, "C-a C-k");
    assert_eq!(editor.kill_ring().latest(), Some("text"));
    assert!(editor.echo_message().contains("Clipboard"));
    press(&mut editor, "C-y");
    assert_eq!(editor.buffer().contents(), "text");
}

struct SlowClipboard;
impl Clipboard for SlowClipboard {
    fn get_text(&mut self) -> Result<String, String> { std::thread::sleep(std::time::Duration::from_millis(700)); Ok("late".into()) }
    fn set_text(&mut self, _: &str) -> Result<(), String> { std::thread::sleep(std::time::Duration::from_millis(700)); Ok(()) }
}

#[test]
fn slow_clipboard_operations_time_out_and_fall_back_to_the_kill_ring() {
    let mut editor = Editor::with_clipboard(Buffer::new(), Box::new(SlowClipboard)).unwrap();
    editor.kill_ring_mut().kill_new("ring".to_owned());
    let started = std::time::Instant::now();
    press(&mut editor, "C-y");
    assert!(started.elapsed() < std::time::Duration::from_millis(650));
    assert_eq!(editor.buffer().contents(), "ring");
    assert_eq!(editor.echo_message(), "Clipboard error: clipboard operation timed out");
}

#[test]
#[ignore = "requires a running Wayland clipboard"]
fn system_clipboard_round_trip() {
    let mut clipboard = omashu_emacs::clipboard::SystemClipboard::new();
    clipboard.set_text("omashu-emacs clipboard round trip").unwrap();
    assert_eq!(clipboard.get_text().unwrap(), "omashu-emacs clipboard round trip");
}
