use std::time::{Duration, Instant};

use my_emacs::{buffer::Buffer, editor::Editor, keys::Key, which_key::MAX_DESCRIPTION_LENGTH};

fn press(editor: &mut Editor, notation: &str) { editor.handle_key(notation.parse::<Key>().unwrap()); }

#[test]
fn replays_which_key_recording_after_the_recorded_idle_delay() {
    let oracle: serde_json::Value = serde_json::from_str(include_str!("../fixtures/which-key.json")).unwrap();
    assert_eq!(oracle["idle_delay"], 0.4);
    assert_eq!(oracle["max_description_length"], MAX_DESCRIPTION_LENGTH);
    assert_eq!(oracle["sort_order"], "which-key-key-order-alpha");
    assert!(oracle["pages"].as_array().unwrap().iter().any(|page| page["prefix"] == "C-x"));

    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.set_frame_size(120, 24);
    press(&mut editor, "C-x");
    let before = Instant::now();
    assert!(!editor.tick(before + Duration::from_millis(399)));
    assert!(editor.which_key_rows().is_empty());
    assert!(editor.tick(before + Duration::from_millis(401)));
    let rows = editor.which_key_rows();
    assert!(rows.iter().any(|row| row.contains("C-s → save-buffer")));
    assert!(rows.windows(2).all(|pair| pair[0] <= pair[1]), "continuations are alphabetical");

    press(&mut editor, "C-s");
    assert!(editor.which_key_rows().is_empty(), "completed sequence closes popup");
    press(&mut editor, "C-x");
    press(&mut editor, "C-g");
    assert!(editor.which_key_rows().is_empty(), "C-g closes popup");
}

#[test]
fn ruby_prefix_uses_command_names_and_truncates_long_descriptions() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.bind_global("H-o n", "ruby-path-to-constant").unwrap();
    editor.bind_global("H-o p", "ruby-command-".repeat(8)).unwrap();
    press(&mut editor, "H-o");
    assert!(editor.tick(Instant::now() + Duration::from_secs(1)));
    let rows = editor.which_key_rows().join("\n");
    assert!(rows.contains("n → ruby-path-to-constant"));
    assert!(rows.contains('…'));
}
