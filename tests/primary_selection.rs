use std::{str::FromStr, time::Duration};

use omashu_emacs::{
    buffer::Buffer,
    clipboard::InMemoryClipboard,
    editor::Editor,
    keys::Key,
    mouse::{MouseEvent, MouseEventKind, MousePosition},
};

fn key(notation: &str) -> Key { Key::from_str(notation).unwrap() }
fn press(editor: &mut Editor, keys: &str) { for notation in keys.split(' ') { editor.handle_key(key(notation)); } }

fn editor_with_primary(text: &str) -> (Editor, InMemoryClipboard) {
    let clipboard = InMemoryClipboard::new();
    let mut buffer = Buffer::new();
    buffer.insert_str(text);
    (Editor::with_clipboard(buffer, Box::new(clipboard.clone())).unwrap(), clipboard)
}

fn publish_when_idle(editor: &mut Editor) {
    let deadline = editor.next_deadline().expect("active region schedules PRIMARY publication");
    assert!(!editor.tick(deadline - Duration::from_nanos(1)), "PRIMARY is not published before its idle deadline");
    assert!(editor.tick(deadline), "PRIMARY is published at its idle deadline");
}

#[test]
fn keyboard_regions_publish_primary_after_one_stable_idle_delay() {
    let (mut editor, clipboard) = editor_with_primary("abcdefghijklmnopqrstuvwxyz");

    press(&mut editor, "C-a C-SPC C-f C-f C-f");
    assert_eq!(clipboard.primary_text(), None);
    publish_when_idle(&mut editor);
    assert_eq!(clipboard.primary_text().as_deref(), Some("abc"));

    press(&mut editor, "C-f C-f");
    assert_eq!(clipboard.primary_text().as_deref(), Some("abc"), "extending is debounced");
    publish_when_idle(&mut editor);
    assert_eq!(clipboard.primary_text().as_deref(), Some("abcde"));

    press(&mut editor, "C-f C-g");
    assert_eq!(clipboard.primary_text().as_deref(), Some("abcde"), "deactivation keeps the last PRIMARY selection");
}

#[test]
fn select_all_and_expand_region_publish_active_regions() {
    let (mut editor, clipboard) = editor_with_primary("alpha beta");
    press(&mut editor, "C-x h");
    publish_when_idle(&mut editor);
    assert_eq!(clipboard.primary_text().as_deref(), Some("alpha beta"));

    let (mut editor, clipboard) = editor_with_primary("word");
    press(&mut editor, "C-a H-e");
    let selected = editor.buffer().region_text().expect("expand-region activates a region");
    publish_when_idle(&mut editor);
    assert_eq!(clipboard.primary_text().as_deref(), Some(selected.as_str()));
}

#[test]
fn a_burst_of_region_extensions_performs_one_primary_write() {
    let (mut editor, clipboard) = editor_with_primary(&"x".repeat(100));
    press(&mut editor, "C-a C-SPC");
    for _ in 0..50 { press(&mut editor, "C-f"); }
    assert_eq!(clipboard.primary_text(), None);
    assert_eq!(clipboard.primary_set_count(), 0, "extensions do not write PRIMARY");
    publish_when_idle(&mut editor);
    assert_eq!(clipboard.primary_text().as_deref(), Some("xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx"));
    assert_eq!(clipboard.primary_set_count(), 1, "the burst performs exactly one PRIMARY write");
    assert!(editor.next_deadline().is_none(), "the burst schedules exactly one completed publication");
}

#[test]
fn killing_an_unpublished_region_publishes_it_before_removing_its_text() {
    let (mut editor, clipboard) = editor_with_primary("alpha beta");
    press(&mut editor, "C-a C-SPC C-f C-f C-f C-f C-f C-w");
    assert_eq!(clipboard.primary_text().as_deref(), Some("alpha"));
    assert_eq!(editor.buffer().contents(), " beta");
}

#[test]
fn double_click_publishes_immediately_and_middle_click_yanks_this_editors_primary() {
    let (mut editor, clipboard) = editor_with_primary("alpha ");
    let at = Duration::from_millis(10);
    editor.handle_mouse_with_gutter(MouseEvent::new(MouseEventKind::Down, MousePosition::cell(2, 1), Default::default(), at), false);
    editor.handle_mouse_with_gutter(MouseEvent::new(MouseEventKind::Up, MousePosition::cell(2, 1), Default::default(), at + Duration::from_millis(1)), false);
    editor.handle_mouse_with_gutter(MouseEvent::new(MouseEventKind::Down, MousePosition::cell(2, 1), Default::default(), at + Duration::from_millis(10)), false);
    editor.handle_mouse_with_gutter(MouseEvent::new(MouseEventKind::Up, MousePosition::cell(2, 1), Default::default(), at + Duration::from_millis(11)), false);
    assert_eq!(clipboard.primary_text().as_deref(), Some("alpha"));

    let click = MousePosition::cell(7, 1);
    editor.handle_mouse_with_gutter(MouseEvent::with_button(omashu_emacs::mouse::MouseButton::Middle, MouseEventKind::Down, click, Default::default(), at + Duration::from_millis(20)), false);
    editor.handle_mouse_with_gutter(MouseEvent::with_button(omashu_emacs::mouse::MouseButton::Middle, MouseEventKind::Up, click, Default::default(), at + Duration::from_millis(21)), false);
    assert_eq!(editor.buffer().contents(), "alpha alpha");
}

// User report (L13): "I could paste into the new app, but not from it (using middle click)".
// End to end against the real Wayland primary selection; opt-in like the M6 clipboard round trip:
//   devenv shell -- cargo test --test primary_selection -- --ignored
#[test]
#[ignore = "needs a Wayland session with wl-clipboard"]
fn keyboard_region_reaches_the_system_primary_selection() {
    let mut buffer = omashu_emacs::buffer::Buffer::new();
    buffer.insert_str("probe-primary-xyz rest");
    let mut editor = Editor::with_system_clipboard(buffer).unwrap();
    press(&mut editor, "M-<");
    press(&mut editor, "C-SPC");
    for _ in 0.."probe-primary-xyz".len() { press(&mut editor, "C-f"); }
    publish_when_idle(&mut editor);
    std::thread::sleep(Duration::from_millis(300));
    let output = std::process::Command::new("wl-paste").args(["--primary", "--no-newline"]).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stdout), "probe-primary-xyz", "stderr: {}", String::from_utf8_lossy(&output.stderr));
}

// L13: the running editor kept clearing the system PRIMARY: an active but EMPTY region (C-SPC alone)
// was published as "", and unchanged regions were published again. Emacs's select-active-regions only
// publishes when use-region-p holds (a non-empty region) and the text changed.
#[test]
fn an_empty_active_region_never_clears_primary() {
    let (mut editor, clipboard) = editor_with_primary("alpha beta");
    clipboard.set_primary_text("from another app");
    press(&mut editor, "C-a C-SPC");
    if let Some(deadline) = editor.next_deadline() { editor.tick(deadline); }
    assert_eq!(clipboard.primary_text().as_deref(), Some("from another app"), "an empty region must not replace PRIMARY");
    assert_eq!(clipboard.primary_set_count(), 0);
}

#[test]
fn an_unchanged_region_is_published_once() {
    let (mut editor, clipboard) = editor_with_primary("alpha beta");
    press(&mut editor, "C-a C-SPC C-f C-f");
    publish_when_idle(&mut editor);
    assert_eq!(clipboard.primary_set_count(), 1);
    press(&mut editor, "C-f C-b"); // the region moves and comes back to the same text
    if let Some(deadline) = editor.next_deadline() { editor.tick(deadline); }
    assert_eq!(clipboard.primary_text().as_deref(), Some("al"));
    assert_eq!(clipboard.primary_set_count(), 1, "the same text is not published again");
}

#[test]
fn reselecting_the_same_text_after_another_app_publishes_again() {
    let (mut editor, clipboard) = editor_with_primary("alpha beta");
    press(&mut editor, "C-a C-SPC C-f C-f");
    publish_when_idle(&mut editor);
    clipboard.set_primary_text("from another app");
    press(&mut editor, "C-g C-a C-SPC C-f C-f");
    publish_when_idle(&mut editor);
    assert_eq!(clipboard.primary_text().as_deref(), Some("al"), "a fresh selection wins over the other app's");
}
