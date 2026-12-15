use std::str::FromStr;

use my_emacs::{buffer::Buffer, editor::Editor, keys::Key};

fn failing_eval(editor: &mut Editor, message: &str) {
    editor.eval(&format!("raise {:?}", message), "windows_echo_area.rb");
}

fn bottom(editor: &Editor) -> usize {
    editor.window_snapshots().into_iter().next().expect("sole window").edges[3]
}

#[test]
fn echo_area_resizes_window_layout_and_clears_on_the_next_command() {
    let mut editor = Editor::new(Buffer::new()).expect("editor");
    editor.set_frame_size(80, 24);

    failing_eval(&mut editor, "short");
    assert_eq!(bottom(&editor), 24, "a one-screen-line echo keeps the ordinary window height");

    failing_eval(&mut editor, &"x".repeat(130));
    assert_eq!(bottom(&editor), 23, "a two-screen-line echo takes one row from the ordinary window");

    failing_eval(&mut editor, &"x".repeat(800));
    assert_eq!(bottom(&editor), 18, "the mini-window is capped at one quarter of a 24-line frame");

    editor.handle_key(Key::from_str("a").expect("key"));
    assert_eq!(bottom(&editor), 24, "the next command clears the echo area and restores the ordinary window");
}
