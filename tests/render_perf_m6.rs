//! Rendering must copy only the viewport, not every line in a large rope.

use std::time::{Duration, Instant};

use omashu_emacs::{
    buffer::Buffer,
    editor::Editor,
    render::{bottom_area_layout, layout_frame_windows},
};

#[test]
fn rendering_a_large_buffer_copies_only_the_viewport() {
    let line = "the quick brown fox jumps over the lazy dog 0123456789\n";
    let mut buffer = Buffer::new();
    buffer.insert_str(&line.repeat(4 * 1024 * 1024 / line.len()));
    buffer.set_point(buffer.size()).unwrap();
    let editor = Editor::new(buffer).unwrap();
    let bottom = bottom_area_layout(50, "", None);

    let start = Instant::now();
    for _ in 0..200 {
        let inputs = editor.render_window_inputs(200, bottom.buffer_rows);
        let _ = layout_frame_windows(200, 50, &bottom, inputs);
    }
    let elapsed = start.elapsed();
    eprintln!("200 200x50 renders of a 4 MB buffer took {elapsed:?}");
    assert!(elapsed < Duration::from_secs(3), "200 200x50 renders of a 4 MB buffer took {elapsed:?}");
}
