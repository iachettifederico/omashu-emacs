use omashu_emacs::render::{
    background_rectangles_with_fake_cursors, layout_frame_windows, BackgroundRectangle,
    BottomAreaLayout, FakeCursorRenderInput, WindowRenderInput,
};

fn window(id: usize, edges: [usize; 4], name: &str, first_line: usize, lines: &[&str]) -> WindowRenderInput {
    WindowRenderInput {
        id,
        edges,
        buffer_name: name.into(),
        first_line,
        line_count: first_line + lines.len(),
        lines: lines.iter().map(|line| (*line).into()).collect(),
        dired_decorations: vec![None; lines.len()],
        face_runs: vec![],
        point: (first_line, 0),
        region: None,
        selected: true,
        modified: false,
    }
}

#[test]
fn fake_cursors_use_mc_face_and_number_gutter_cells() {
    let frame = layout_frame_windows(20, 5, &BottomAreaLayout { buffer_rows: 5, rows: vec![], cursor: None }, vec![
        window(1, [0, 0, 20, 5], "one", 0, &["alpha", "bravo", "charlie"]),
    ]);
    let rectangles = background_rectangles_with_fake_cursors(&frame, &[
        FakeCursorRenderInput { window_id: 1, point: (0, 1), region: None },
        FakeCursorRenderInput { window_id: 1, point: (1, 2), region: None },
        FakeCursorRenderInput { window_id: 1, point: (2, 3), region: None },
    ]);
    assert_eq!(rectangles.iter().filter(|rectangle| rectangle.face == "mc/cursor-face").collect::<Vec<_>>(), vec![
        &BackgroundRectangle { row: 0, start_col: 5, end_col: 6, face: "mc/cursor-face" },
        &BackgroundRectangle { row: 1, start_col: 6, end_col: 7, face: "mc/cursor-face" },
        &BackgroundRectangle { row: 2, start_col: 7, end_col: 8, face: "mc/cursor-face" },
    ]);
}

#[test]
fn fake_cursor_at_end_of_line_has_a_cell() {
    let frame = layout_frame_windows(12, 3, &BottomAreaLayout { buffer_rows: 3, rows: vec![], cursor: None }, vec![
        window(1, [0, 0, 12, 3], "one", 0, &["four"]),
    ]);
    assert!(background_rectangles_with_fake_cursors(&frame, &[
        FakeCursorRenderInput { window_id: 1, point: (0, 4), region: None },
    ]).contains(&BackgroundRectangle { row: 0, start_col: 8, end_col: 9, face: "mc/cursor-face" }));
}

#[test]
fn fake_region_spans_lines_with_gutter_offset() {
    let frame = layout_frame_windows(12, 4, &BottomAreaLayout { buffer_rows: 4, rows: vec![], cursor: None }, vec![
        window(1, [0, 0, 12, 4], "one", 0, &["abcd", "efgh", "ijkl"]),
    ]);
    let rectangles = background_rectangles_with_fake_cursors(&frame, &[
        FakeCursorRenderInput { window_id: 1, point: (0, 0), region: Some(((0, 2), (1, 3))) },
    ]);
    assert_eq!(rectangles.iter().filter(|rectangle| rectangle.face == "region").collect::<Vec<_>>(), vec![
        &BackgroundRectangle { row: 0, start_col: 6, end_col: 8, face: "region" },
        &BackgroundRectangle { row: 1, start_col: 4, end_col: 7, face: "region" },
    ]);
}

#[test]
fn offscreen_fake_cursor_has_no_rectangle() {
    let frame = layout_frame_windows(12, 3, &BottomAreaLayout { buffer_rows: 3, rows: vec![], cursor: None }, vec![
        window(1, [0, 0, 12, 3], "one", 10, &["ten", "eleven"]),
    ]);
    assert!(!background_rectangles_with_fake_cursors(&frame, &[
        FakeCursorRenderInput { window_id: 1, point: (2, 0), region: None },
    ]).iter().any(|rectangle| rectangle.face == "mc/cursor-face"));
}

#[test]
fn fake_cursors_only_draw_in_the_window_for_their_buffer() {
    let frame = layout_frame_windows(24, 3, &BottomAreaLayout { buffer_rows: 3, rows: vec![], cursor: None }, vec![
        window(1, [0, 0, 12, 3], "one", 0, &["left"]),
        window(2, [12, 0, 24, 3], "two", 0, &["right"]),
    ]);
    let rectangles = background_rectangles_with_fake_cursors(&frame, &[
        FakeCursorRenderInput { window_id: 1, point: (0, 1), region: None },
    ]);
    assert!(rectangles.contains(&BackgroundRectangle { row: 0, start_col: 5, end_col: 6, face: "mc/cursor-face" }));
    assert!(!rectangles.iter().any(|rectangle| rectangle.face == "mc/cursor-face" && rectangle.start_col >= 12));
}
