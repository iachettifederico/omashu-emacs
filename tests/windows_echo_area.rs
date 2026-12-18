use std::str::FromStr;

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::Key};

fn failing_eval(editor: &mut Editor, message: &str) {
    editor.eval(&format!("raise {:?}", message), "windows_echo_area.rb");
}

fn bottom(editor: &Editor) -> usize {
    editor.window_snapshots().into_iter().next().expect("sole window").edges[3]
}

fn press(editor: &mut Editor, keys: &str) {
    for key in keys.split_whitespace() {
        editor.handle_key(Key::from_str(key).expect("key"));
    }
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

#[test]
fn echo_growth_shrinks_only_the_window_above_the_minibuffer() {
    let mut editor = Editor::new(Buffer::new()).expect("editor");
    editor.set_frame_size(80, 24);
    press(&mut editor, "C-x 2");
    assert_eq!(editor.window_snapshots().iter().map(|window| window.edges).collect::<Vec<_>>(),
        vec![[0, 1, 80, 13], [0, 13, 80, 24]], "the split is made while the echo area is one line");

    failing_eval(&mut editor, &"x".repeat(84));
    assert_eq!(editor.window_snapshots().iter().map(|window| window.edges).collect::<Vec<_>>(),
        vec![[0, 1, 80, 13], [0, 13, 80, 23]],
        "a grown echo area takes its row only from the bottom-most window");
}
