use std::time::Duration;

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::Key};

fn org(text: &str) -> Editor {
    let mut buffer = Buffer::new();
    buffer.set_mode_name("org-mode");
    buffer.insert_str(text);
    let mut editor = Editor::new(buffer).unwrap();
    editor.set_current_mode_name("org-mode");
    editor
}

fn press(editor: &mut Editor, key: &str) { editor.handle_key(key.parse::<Key>().unwrap()); }
fn toggle_org_modern(editor: &mut Editor) { press(editor, "M-x"); for character in "org-modern-mode".chars() { editor.handle_key(Key::named(omashu_emacs::keys::KeyBase::Char(character))); } press(editor, "RET"); }

#[test]
fn recorded_org_modern_replacements_and_faces_replay() {
    let source = "* TODO [#A] First :red:blue:\n** DONE Second :done:\n*** Third\n**** Fourth\n- [ ] unchecked\n- [X] checked\n<2026-12-17 Wed>\n-----\n";
    let editor = org(source);
    let buffer = editor.buffer();
    assert_eq!(buffer.visible_line_text(0), Some("▼  TODO   #A  First : red : blue :".into()));
    assert_eq!(buffer.visible_line_text(1), Some("▽  DONE  Second : done :".into()));
    assert_eq!(buffer.visible_line_text(2), Some("⯆ Third".into()));
    assert_eq!(buffer.visible_line_text(3), Some("▿ Fourth".into()));
    assert_eq!(buffer.visible_line_text(4), Some("– □ unchecked".into()));
    assert_eq!(buffer.visible_line_text(5), Some("– ☑ checked".into()));
    assert_eq!(buffer.visible_line_text(6), Some(" 2026-12-17 Wed ".into()));
    let faces = buffer.highlights(0, usize::MAX);
    for face in ["org-modern-todo", "org-modern-done", "org-modern-priority", "org-modern-tag", "org-modern-date-active", "org-modern-horizontal-rule"] {
        assert!(faces.iter().any(|(_, _, _, actual)| actual == face), "missing {face}: {faces:?}");
    }
}

#[test]
fn recorded_org_modern_full_replay() {
    let recording: serde_json::Value = serde_json::from_str(include_str!("../fixtures/org-m16-ext.json")).unwrap();
    let runs = recording["org_modern"]["runs"].as_array().unwrap();
    let source = runs.iter().map(|run| run["text"].as_str().unwrap()).collect::<String>();
    let editor = org(&source);
    let buffer = editor.buffer();
    let faces = buffer.highlights(0, usize::MAX);
    let mut mismatches = Vec::new();
    for run in runs {
        let start = run["start"].as_u64().unwrap() as usize - 1;
        let end = run["end"].as_u64().unwrap() as usize - 1;
        let display = match run["display"].as_str() {
            Some("(space :width (3))") => "   ".into(),
            Some("(space :width (org-modern--table-sp-width))") | Some("(space :width (- text 1))") => " ".into(),
            Some(display) => display.into(),
            None if !run["invisible"].is_null() => String::new(),
            None => run["text"].as_str().unwrap().into(),
        };
        let actual_display = buffer.display_text(start, end);
        let expected_face = run["face"].as_str();
        let face_end = if run["text"].as_str().is_some_and(|text| text.ends_with('\n')) { end.saturating_sub(1) } else { end };
        let actual_face = expected_face.is_none_or(|face| (face == "font-lock-keyword-face" && run["text"].as_str().is_some_and(|text| text.chars().all(|character| character == '\n')))
            || start == face_end || faces.iter().any(|(line, first, last, actual)| {
                let line_start = buffer.line_start(*line).unwrap();
                line_start + *first <= start && face_end <= line_start + *last && actual == face
            }));
        if actual_display != display || !actual_face { mismatches.push(format!("{start}..{end}: display {actual_display:?} != {display:?}, face {:?}", expected_face)); }
    }
    // The text renderer has no box primitive; boxed faces use their recorded colors
    // and backgrounds. Stretch spaces, including the horizontal rule, are spaces.
    // Newlines are layout delimiters rather than drawable glyphs, so their face has no cell.
    assert!(mismatches.is_empty(), "{} org-modern replay mismatches (first 10):\n{}", mismatches.len(), mismatches.iter().take(10).cloned().collect::<Vec<_>>().join("\n"));
}

#[test]
fn replacement_ranges_normalize_motion_edit_incrementally_and_keep_folding() {
    let mut editor = org("* Heading\n- [ ] task\nbody\n");
    editor.goto_char(0).unwrap();
    editor.handle_key("C-f".parse::<Key>().unwrap());
    assert_eq!(editor.buffer().point_char_index(), 1);
    editor.goto_char(12).unwrap();
    editor.handle_key("C-f".parse::<Key>().unwrap());
    assert_eq!(editor.buffer().point_char_index(), 15);
    editor.goto_char(0).unwrap();
    editor.handle_key("*".parse::<Key>().unwrap());
    assert_eq!(editor.buffer().visible_line_text(0), Some("▽ Heading".into()));
    editor.goto_char(0).unwrap();
    editor.handle_key("TAB".parse::<Key>().unwrap());
    assert_eq!(editor.buffer().visible_line_text(0), Some("▽ Heading...".into()));
}

#[test]
fn org_modern_mode_toggles_off_to_plain_org_display() {
    let mut editor = org("* TODO Heading\n- [ ] task\n");
    assert_eq!(editor.buffer().visible_line_text(0), Some("▼  TODO  Heading".into()));
    toggle_org_modern(&mut editor);
    assert_eq!(editor.buffer().visible_line_text(0), Some("* TODO Heading".into()));
    assert_eq!(editor.buffer().visible_line_text(1), Some("- [ ] task".into()));
}

#[test]
fn plain_buffer_has_no_org_modern_projection() {
    let mut buffer = Buffer::new();
    buffer.insert_str("* TODO [ ]\n");
    assert_eq!(buffer.visible_line_text(0), Some("* TODO [ ]".into()));
    assert!(buffer.invisible_ranges().is_empty());
    let _ = Duration::ZERO;
}
