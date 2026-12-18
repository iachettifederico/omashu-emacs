use std::{fs, os::unix::fs::PermissionsExt, str::FromStr};

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::Key};

fn press(editor: &mut Editor, keys: &str) { for key in keys.split_whitespace() { editor.handle_key(Key::from_str(key).unwrap()); } }
fn answer(editor: &mut Editor, text: &str) { for key in ["DEL"; 64] { editor.handle_key(Key::from_str(key).unwrap()); } for character in text.chars() { editor.handle_key(Key::from_str(&character.to_string()).unwrap()); } press(editor, "RET"); }

#[test]
fn file_prompts_keep_the_originating_buffer_when_server_opens_another_file() {
    let root = tempfile::tempdir().unwrap();
    for (command, reply) in [("d", "y"), ("r", "renamed"), ("m", "u+x")] {
        let a = root.path().join(format!("a-{command}")); let b = root.path().join(format!("b-{command}"));
        fs::write(&a, "A").unwrap(); fs::write(&b, "B").unwrap(); fs::set_permissions(&a, fs::Permissions::from_mode(0o644)).unwrap();
        let mut editor = Editor::new(Buffer::open(&a).unwrap()).unwrap();
        press(&mut editor, &format!("H-D {command}"));
        editor.server_open(&b, None, None, false).unwrap();
        if command == "r" || command == "m" { answer(&mut editor, reply); } else { press(&mut editor, "y"); }
        assert_eq!(fs::read_to_string(&b).unwrap(), "B", "{command} must not affect the newly current buffer");
        match command {
            "d" => assert!(!a.exists()),
            "r" => assert!(root.path().join(reply).exists()),
            "m" => assert_eq!(fs::metadata(&a).unwrap().permissions().mode() & 0o777, 0o744),
            _ => unreachable!(),
        }
    }
}

#[test]
fn rename_confirmed_overwrite_replaces_the_destination() {
    let root = tempfile::tempdir().unwrap(); let source = root.path().join("source"); let destination = root.path().join("destination");
    fs::write(&source, "source bytes\n").unwrap(); fs::write(&destination, "destination bytes\n").unwrap();
    let mut editor = Editor::new(Buffer::open(&source).unwrap()).unwrap();
    press(&mut editor, "H-D r"); answer(&mut editor, "destination");
    press(&mut editor, "y");
    assert_eq!(fs::read(&destination).unwrap(), b"source bytes\n");
    assert!(!source.exists(), "a confirmed rename replaces the source atomically");
}

#[test]
fn rename_declined_overwrite_keeps_the_destination() {
    let root = tempfile::tempdir().unwrap(); let source = root.path().join("source"); let destination = root.path().join("destination");
    fs::write(&source, "source bytes\n").unwrap(); fs::write(&destination, "destination must survive\n").unwrap();
    let mut editor = Editor::new(Buffer::open(&source).unwrap()).unwrap();
    press(&mut editor, "H-D r"); answer(&mut editor, "destination"); press(&mut editor, "n");
    assert_eq!(fs::read(&destination).unwrap(), b"destination must survive\n");
    assert!(source.exists(), "a declined overwrite keeps the source");
}

#[test]
fn rename_updates_every_window_and_its_render_input() {
    let root = tempfile::tempdir().unwrap(); let source = root.path().join("source");
    fs::write(&source, "source bytes\n").unwrap();
    let mut editor = Editor::new(Buffer::open(&source).unwrap()).unwrap(); editor.set_frame_size(80, 24);
    press(&mut editor, "C-x 3 H-D r"); answer(&mut editor, "destination");
    assert!(editor.window_snapshots().iter().all(|window| window.buffer == "destination"));
    let inputs = editor.render_window_inputs(80, 24);
    assert_eq!(inputs.len(), 2); assert!(inputs.iter().all(|input| input.buffer_name == "destination" && !input.lines.is_empty()));
}

#[test]
fn rename_keeps_unsaved_edits_modified_and_revisit_does_not_reset_point() {
    let root = tempfile::tempdir().unwrap(); let source = root.path().join("source"); let renamed = root.path().join("renamed");
    fs::write(&source, "one\ntwo\nthree\n").unwrap();
    let mut editor = Editor::new(Buffer::open(&source).unwrap()).unwrap();
    editor.goto_char(8).unwrap(); editor.insert_current_text("changed");
    press(&mut editor, "H-D r"); answer(&mut editor, "renamed");
    assert!(editor.buffer().is_modified(), "rename must retain unsaved edits");
    press(&mut editor, "C-x C-c"); assert!(editor.minibuffer().is_some(), "quit must ask to save renamed edits"); press(&mut editor, "C-g");
    editor.find_file(&renamed).unwrap();
    assert_eq!(editor.buffer().point_char_index(), 15, "revisiting a live buffer retains its point");
}

#[test]
fn server_edit_saves_and_kills_the_buffer_that_started_the_prompt() {
    let root = tempfile::tempdir().unwrap(); let server = root.path().join("server"); let other = root.path().join("other");
    fs::write(&server, "server\n").unwrap(); fs::write(&other, "other\n").unwrap();
    let mut editor = Editor::new(Buffer::new()).unwrap(); editor.server_open(&server, None, None, true).unwrap(); editor.insert_current_text("changed");
    press(&mut editor, "C-x #"); editor.server_open(&other, None, None, false).unwrap(); press(&mut editor, "y");
    assert_eq!(fs::read_to_string(&server).unwrap(), "changedserver\n");
    assert!(!editor.buffer_names().iter().any(|name| name == "server"));
    assert_eq!(fs::read_to_string(&other).unwrap(), "other\n"); assert_eq!(editor.buffer().name(), "other");
}

#[test]
fn failed_server_edit_save_keeps_buffer_and_waiter() {
    let root = tempfile::tempdir().unwrap(); let path = root.path().join("waiting"); fs::write(&path, "one").unwrap();
    let mut editor = Editor::new(Buffer::new()).unwrap(); editor.server_open(&path, None, None, true).unwrap(); editor.insert_current_text(" changed");
    fs::remove_file(&path).unwrap(); fs::create_dir(&path).unwrap();
    press(&mut editor, "C-x # y");
    assert!(editor.buffer_names().iter().any(|name| name == "waiting")); assert!(editor.buffer().is_modified()); assert!(editor.take_server_edit().is_none());
}

#[test]
fn chmod_accepts_emacs_symbolic_forms_and_rejects_malformed_input_without_changing_mode() {
    let root = tempfile::tempdir().unwrap(); let path = root.path().join("mode"); fs::write(&path, "x").unwrap();
    for (input, before, after) in [("u=", 0o764, 0o064), ("u+s", 0o644, 0o4644), ("g+t", 0o644, 0o1644), ("a=r", 0o777, 0o444), ("u+x,g-w", 0o664, 0o744), ("a+X", 0o644, 0o644)] {
        fs::set_permissions(&path, fs::Permissions::from_mode(before)).unwrap(); let mut editor = Editor::new(Buffer::open(&path).unwrap()).unwrap();
        press(&mut editor, "H-D m"); answer(&mut editor, input);
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o7777, after, "{input}");
    }
    fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap(); let mut editor = Editor::new(Buffer::open(&path).unwrap()).unwrap(); press(&mut editor, "H-D m"); answer(&mut editor, "u+q");
    assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o640);
}
