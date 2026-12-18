use std::time::Instant;

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::{Key, KeyBase}, render::{bottom_area_layout, layout_frame_windows}, theme::Theme};

fn editor_at(text: &str, point: usize) -> Editor {
    let mut buffer = Buffer::new();
    buffer.insert_str(text);
    buffer.set_point(point).unwrap();
    Editor::new(buffer).unwrap()
}

#[test]
fn show_paren_marks_the_matching_delimiter_before_an_opener_or_after_a_closer() {
    for (text, point, expected) in [("(x)", 3, (0, 1)), ("(x)", 0, (2, 3)), ("([x])", 4, (1, 2))] {
        let editor = editor_at(text, point);
        let bottom = bottom_area_layout(8, "", None);
        let frame = layout_frame_windows(20, 8, &bottom, editor.render_window_inputs(20, bottom.buffer_rows));
        let highlights = editor.visible_highlights(&frame.windows);
        assert!(highlights[0].1.iter().any(|(_, start, end, face)| (*start, *end, face.as_str()) == (expected.0, expected.1, "show-paren-match")), "{text:?} at {point}");
    }
}

#[test]
fn show_paren_rendering_is_point_local_in_large_buffers() {
    for (text, point) in [(format!("{}(){}", "x".repeat(1_000_000), "x".repeat(8)), 1_000_000), ("x".repeat(1_000_000), 500_000)] {
        let editor = editor_at(&text, point);
        let bottom = bottom_area_layout(80, "", None);
        let started = Instant::now();
        for _ in 0..100 {
            let _ = editor.render_window_inputs(80, bottom.buffer_rows);
        }
        assert!(started.elapsed().as_millis() < 50, "show-paren work took {:?}", started.elapsed());
    }
}

#[test]
fn show_paren_uses_the_recorded_underlined_theme_face() {
    let face = Theme::load().face("show-paren-match").clone();
    assert!(face.underline);
    assert_eq!(face.foreground, Theme::load().face("default").foreground);
}

#[test]
fn yes_or_no_questions_accept_one_key_and_use_the_configured_suffix() {
    use std::{cell::RefCell, rc::Rc};
    let mut editor = Editor::new(Buffer::new()).unwrap();
    let answer = Rc::new(RefCell::new(None));
    let received = Rc::clone(&answer);
    editor.read("Continue?", omashu_emacs::minibuffer::MinibufferKind::YesOrNo, move |_, result| *received.borrow_mut() = result);
    assert_eq!(editor.minibuffer().unwrap().display_prompt, "Continue? (y or n) ");
    editor.handle_key(Key::named(KeyBase::Char('y')));
    assert_eq!(answer.borrow().as_deref(), Some("y"));
}
