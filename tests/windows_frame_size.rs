//! L7 (user): "I could make only 3 splits with a pretty big window (frame)". Splitting,
//! balancing and windmove must use the real frame size reported by the front end, not the
//! 80x24 frame the recordings were made in.

use std::str::FromStr;

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::Key};

fn press(editor: &mut Editor, keys: &str) {
    for key in keys.split(' ') {
        editor.handle_key(Key::from_str(key).unwrap());
    }
}

fn widths(editor: &Editor, columns: usize, lines: usize) -> Vec<usize> {
    editor.window_layout(columns, lines).iter().map(|window| window.edges[2] - window.edges[0]).collect()
}

#[test]
fn the_recording_frame_allows_three_splits_of_one_window() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    for _ in 0..3 {
        press(&mut editor, "C-x 3");
    }
    assert_eq!(editor.window_layout(80, 24).len(), 4);
    press(&mut editor, "C-x 3");
    assert_eq!(editor.window_layout(80, 24).len(), 4, "a 10-column window cannot be split again at 80 columns");
}

#[test]
fn a_wide_frame_allows_more_splits() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.set_frame_size(200, 50);
    for _ in 0..4 {
        press(&mut editor, "C-x 3");
    }
    assert_eq!(editor.window_layout(200, 50).len(), 5, "200 -> 100 -> 50 -> 25 -> 12 columns");
}

#[test]
fn balance_uses_the_real_frame_width() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.set_frame_size(200, 50);
    press(&mut editor, "C-x 3");
    press(&mut editor, "C-x o");
    press(&mut editor, "C-x 3");
    press(&mut editor, "H-w");
    assert_eq!(widths(&editor, 200, 50), vec![67, 67, 66], "three equal columns like Emacs's 27/27/26 at 80");
}
