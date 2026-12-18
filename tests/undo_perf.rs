//! Undo history must cost time proportional to the edit, not to the buffer size
//! (L6: the first version copied and diffed the whole buffer on every command).

use std::time::{Duration, Instant};

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::{Key, KeyBase}};

#[test]
fn typing_in_a_large_buffer_stays_fast_and_undoes_in_amalgamated_groups() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("big.txt");
    let line = "the quick brown fox jumps over the lazy dog 0123456789\n";
    std::fs::write(&path, line.repeat(4 * 1024 * 1024 / line.len())).unwrap();
    let mut editor = Editor::new(Buffer::open(&path).unwrap()).unwrap();
    let original = editor.buffer().contents();

    let start = Instant::now();
    for _ in 0..200 {
        editor.handle_key(Key::named(KeyBase::Char('x')));
    }
    let elapsed = start.elapsed();
    assert!(elapsed < Duration::from_secs(2), "200 keystrokes in a 4 MB buffer took {elapsed:?}");

    // fixtures/undo-amalgamation.json: undo-tree groups self-inserts 21 at a time (45 -> 21/21/3).
    let mut undos = 0;
    while editor.buffer().contents() != original && undos < 20 {
        editor.handle_key("C-/".parse().unwrap());
        undos += 1;
    }
    assert_eq!(editor.buffer().contents(), original, "undo restores the text");
    assert_eq!(undos, 10, "200 self-inserts undo in groups of 21");
}
