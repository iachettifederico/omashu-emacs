//! Ruby line commands must not copy or scan a complete rope (S5, L6).

use std::time::{Duration, Instant};

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::Key};

#[test]
fn duplicate_line_on_a_large_buffer_stays_within_a_generous_bound() {
    let line = "the quick brown fox jumps over the lazy dog 0123456789\n";
    let mut buffer = Buffer::new();
    buffer.insert_str(&line.repeat(4 * 1024 * 1024 / line.len()));
    let mut editor = Editor::new(buffer).unwrap();
    let duplicate = "H-d".parse::<Key>().unwrap();

    let start = Instant::now();
    for _ in 0..200 {
        editor.handle_key(duplicate.clone());
    }
    let elapsed = start.elapsed();
    assert!(elapsed < Duration::from_secs(2), "200 Ruby duplicate-line commands in a 4 MB buffer took {elapsed:?}");
}
