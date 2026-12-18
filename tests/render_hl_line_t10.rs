use omashu_emacs::render::{background_rectangles, FrameWindowLayout, VisibleRow, WindowRenderLayout};

fn window(id: usize, edges: [usize; 4], selected: bool, cursor: Option<(usize, usize)>) -> WindowRenderLayout {
    WindowRenderLayout {
        id,
        edges,
        rows: vec!["file".into(), " mode  --  L1".into()],
        line_numbers: vec![None],
        gutter_columns: 0,
        dired_decorations: vec![None],
        face_runs: vec![],
        visible_rows: (0..9).map(|source_line| VisibleRow { source_line, source_start: 0, source_end: 4 }).collect(),
        mode_line_row: edges[3] - 1,
        text_columns: edges[2] - edges[0],
        top_line: 0,
        cursor: cursor.map(|(row, column)| (row, column, omashu_emacs::render::CursorStyle::Filled)),
        region: vec![],
        selected,
    }
}

#[test]
fn selected_window_gets_a_full_width_hl_line_behind_region_and_text() {
    let frame = FrameWindowLayout {
        columns: 80,
        window_rows: 10,
        bottom_start_row: 10,
        bottom_rows: vec![],
        windows: vec![
            window(1, [0, 0, 40, 10], true, Some((3, 5))),
            window(2, [40, 0, 80, 10], false, Some((3, 5))),
        ],
        dividers: vec![(39, 0, 10)],
    };

    let rectangles = background_rectangles(&frame);
    assert_eq!(rectangles.iter().filter(|rectangle| rectangle.face == "hl-line").collect::<Vec<_>>().as_slice(),
        &[&omashu_emacs::render::BackgroundRectangle { row: 3, start_col: 0, end_col: 40, face: "hl-line" }]);
    let hl = rectangles.iter().position(|rectangle| rectangle.face == "hl-line").unwrap();
    let cursor = rectangles.iter().position(|rectangle| rectangle.face == "cursor").unwrap();
    assert!(hl < cursor, "the current-line background is behind the cursor and text");
}
