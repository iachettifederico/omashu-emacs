use omashu_emacs::{
    minibuffer::{CandidateLine, MinibufferView},
    render::{background_rectangles, background_rectangles_with_fake_cursors, bottom_area_layout, layout_frame_windows, BackgroundRectangle, CursorStyle, FakeCursorRenderInput, RegionSegment, WindowRenderInput},
};

fn window(
    edges: [usize; 4], buffer_name: &str, lines: &[&str], point: (usize, usize), top_line: usize, selected: bool, modified: bool,
) -> WindowRenderInput {
    WindowRenderInput {
        id: edges[0] + edges[1] * 100,
        edges,
        buffer_name: buffer_name.into(),
        first_line: top_line,
        line_count: lines.len(),
        lines: lines.iter().map(|line| (*line).into()).collect(),
        dired_decorations: vec![],
        face_runs: vec![],
        point,
        region: None,
        selected,
        modified,
    }
}

#[test]
fn one_window_uses_the_rows_above_the_bottom_area_and_puts_its_mode_line_last() {
    let bottom = bottom_area_layout(8, "echo", None);
    let frame = layout_frame_windows(20, 8, &bottom, vec![window([0, 1, 20, 7], "notes", &["one", "two"], (0, 0), 0, true, false)]);

    assert_eq!(frame.window_rows, 7);
    assert_eq!(frame.bottom_start_row, 7);
    assert_eq!(frame.bottom_rows.iter().map(|row| row.text.as_str()).collect::<Vec<_>>(), ["echo"]);
    let rendered = &frame.windows[0];
    assert_eq!(rendered.rows, ["one", "two", "", "", "", " notes  --  L1"]);
    assert_eq!(rendered.mode_line_row, 6);
    assert_eq!(rendered.cursor, Some((1, 4, CursorStyle::Filled)));
}

#[test]
fn side_by_side_windows_reserve_the_left_divider_and_clip_text_to_their_columns() {
    let bottom = bottom_area_layout(8, "", None);
    let frame = layout_frame_windows(10, 8, &bottom, vec![
        window([0, 1, 5, 7], "left", &["abcdefgh"], (0, 3), 0, true, false),
        window([5, 1, 10, 7], "right", &["uvwxyz"], (0, 0), 0, false, true),
    ]);

    assert_eq!(frame.windows[0].text_columns, 0);
    assert_eq!(frame.windows[0].rows[0], "");
    assert_eq!(frame.dividers, vec![(4, 1, 7)]);
    assert_eq!(frame.windows[1].text_columns, 1);
    assert_eq!(frame.windows[1].rows[0], "u");
    assert_eq!(frame.windows[0].cursor, Some((1, 4, CursorStyle::Filled)));
    assert_eq!(frame.windows[1].cursor, Some((1, 4, CursorStyle::Hollow)));
}

#[test]
fn top_and_bottom_windows_each_end_with_a_mode_line() {
    let bottom = bottom_area_layout(10, "", None);
    let frame = layout_frame_windows(20, 10, &bottom, vec![
        window([0, 1, 20, 5], "top", &["a"], (0, 0), 0, true, false),
        window([0, 5, 20, 9], "bottom", &["b"], (0, 0), 0, false, false),
    ]);
    assert_eq!(frame.windows.iter().map(|window| window.mode_line_row).collect::<Vec<_>>(), [4, 8]);
    assert_eq!(frame.windows.iter().map(|window| window.rows.last().unwrap().as_str()).collect::<Vec<_>>(), [" top  --  L1", " bottom  --  L1"]);
}

#[test]
fn minibuffer_candidates_take_the_last_rows_and_shrink_window_bodies() {
    let minibuffer = MinibufferView {
        display_prompt: "2    Pick: ".into(), input_start_column: 11, point_column: 0,
        candidates: vec![CandidateLine { text: "one".into(), annotation: None, selected: true }, CandidateLine { text: "two".into(), annotation: None, selected: false }],
    };
    let bottom = bottom_area_layout(10, "", Some(&minibuffer));
    let frame = layout_frame_windows(20, 10, &bottom, vec![window([0, 1, 20, 7], "x", &["line"], (0, 0), 0, true, false)]);
    assert_eq!(frame.bottom_start_row, 7);
    assert_eq!(frame.bottom_rows.len(), 3);
    assert_eq!(frame.windows[0].rows.len(), 6, "five body rows plus a mode line fit above minibuffer");
}

#[test]
fn each_window_scrolls_its_same_buffer_view_independently() {
    let lines = (0..20).map(|line| format!("line-{line}")).collect::<Vec<_>>();
    let bottom = bottom_area_layout(12, "", None);
    let frame = layout_frame_windows(20, 12, &bottom, vec![
        WindowRenderInput { id: 1, edges: [0, 1, 20, 6], buffer_name: "same".into(), first_line: 8, line_count: 20, lines: lines[8..12].to_vec(), dired_decorations: vec![], face_runs: vec![], point: (10, 0), region: None, selected: true, modified: false },
        WindowRenderInput { id: 2, edges: [0, 6, 20, 11], buffer_name: "same".into(), first_line: 0, line_count: 20, lines: lines[..4].to_vec(), dired_decorations: vec![], face_runs: vec![], point: (1, 0), region: None, selected: false, modified: false },
    ]);
    assert_eq!(frame.windows[0].top_line, 8);
    assert_eq!(frame.windows[1].top_line, 0);
}

#[test]
fn mode_line_format_is_exact_for_clean_and_modified_buffers() {
    let bottom = bottom_area_layout(5, "", None);
    let frame = layout_frame_windows(40, 5, &bottom, vec![
        window([0, 1, 20, 4], "clean", &["a", "b"], (1, 0), 0, true, false),
        window([20, 1, 40, 4], "dirty", &["a", "b"], (1, 0), 0, false, true),
    ]);
    assert_eq!(frame.windows[0].rows.last(), Some(&" clean  --  L2".into()));
    assert_eq!(frame.windows[1].rows.last(), Some(&" dirty  **  L2".into()));
}

// Milestone 2 L15 (user screenshot): the candidate highlight bled into the row below.
// Highlights are now rectangles built by cell_rect; pin that one row is exactly one line.
#[test]
fn cell_rect_covers_exactly_its_rows() {
    use omashu_emacs::render::cell_rect;
    let (_, top, _, bottom) = cell_rect(3..4, 0..80, 10.0);
    let (_, next_top, _, _) = cell_rect(4..5, 0..80, 10.0);
    assert_eq!(next_top, bottom, "consecutive rows touch but never overlap");
    let (_, two_top, _, two_bottom) = cell_rect(3..5, 0..80, 10.0);
    assert_eq!(two_bottom - two_top, 2.0 * (bottom - top));
    let (left, _, right, _) = cell_rect(0..1, 5..6, 10.0);
    assert_eq!(right - left, 10.0, "one cell wide");
}

#[test]
// S9/L19: wrapping fills each visible screen row, so this region starts on the
// second wrapped row of `aaaaaa`, rather than the next truncated source line.
fn selected_window_region_is_wrapped_and_drawn_as_region_background() {
    let bottom = bottom_area_layout(8, "", None);
    let frame = layout_frame_windows(12, 8, &bottom, vec![
        WindowRenderInput {
            id: 1, edges: [0, 1, 6, 7], buffer_name: "left".into(), first_line: 0, line_count: 4,
            lines: vec!["aaaaaa".into(), "bbbbbb".into(), "cccccc".into(), "dddddd".into()],
            dired_decorations: vec![],
            face_runs: vec![],
            point: (0, 0), region: Some(((0, 2), (3, 4))), selected: true, modified: false,
        },
        WindowRenderInput {
            id: 2, edges: [6, 1, 12, 7], buffer_name: "right".into(), first_line: 1, line_count: 4,
            lines: vec!["bbbbbb".into(), "cccccc".into(), "dddddd".into()],
            dired_decorations: vec![],
            face_runs: vec![],
            point: (1, 0), region: Some(((0, 2), (3, 4))), selected: false, modified: false,
        },
    ]);

    assert_eq!(frame.windows[0].region, vec![
        RegionSegment { row: 3, start_col: 4, end_col: 5 },
        RegionSegment { row: 4, start_col: 4, end_col: 5 },
        RegionSegment { row: 5, start_col: 4, end_col: 5 },
    ]);
    assert!(frame.windows[1].region.is_empty(), "non-selected windows never highlight regions");
    assert!(frame.windows[0].region.iter().all(|segment| segment.row < frame.windows[0].mode_line_row && segment.end_col <= frame.windows[0].edges[0] + frame.windows[0].gutter_columns + frame.windows[0].text_columns));
    let rectangles = background_rectangles(&frame);
    for rectangle in [
        BackgroundRectangle { row: 3, start_col: 4, end_col: 5, face: "region" },
        BackgroundRectangle { row: 4, start_col: 4, end_col: 5, face: "region" },
        BackgroundRectangle { row: 5, start_col: 4, end_col: 5, face: "region" },
    ] {
        assert!(rectangles.contains(&rectangle), "redraw backgrounds must contain {rectangle:?}");
    }
}

#[test]
// S9/L19: the final source line also contributes its continuation row.
fn right_window_region_uses_its_left_edge_across_wrapped_rows() {
    let bottom = bottom_area_layout(5, "", None);
    let frame = layout_frame_windows(12, 5, &bottom, vec![
        window([0, 0, 6, 4], "left", &["aaaa"], (0, 0), 0, false, false),
        WindowRenderInput {
            id: 2, edges: [6, 0, 12, 4], buffer_name: "right".into(), first_line: 1, line_count: 3,
            lines: vec!["bbbbbb".into(), "cccccc".into()], dired_decorations: vec![], face_runs: vec![], point: (1, 0), region: Some(((0, 2), (2, 4))), selected: true, modified: false,
        },
    ]);
    assert_eq!(frame.windows[1].region, vec![
        RegionSegment { row: 0, start_col: 10, end_col: 12 },
        RegionSegment { row: 1, start_col: 10, end_col: 12 },
        RegionSegment { row: 2, start_col: 10, end_col: 12 },
    ]);
}

#[test]
fn hl_line_and_fake_cursor_use_wrapped_source_rows() {
    let bottom = bottom_area_layout(5, "", None);
    let frame = layout_frame_windows(12, 5, &bottom, vec![window([0, 0, 12, 4], "x", &["abcdefghi"], (0, 8), 0, true, false)]);
    let highlights = background_rectangles(&frame).into_iter().filter(|rectangle| rectangle.face == "hl-line").collect::<Vec<_>>();
    assert_eq!(highlights, vec![
        BackgroundRectangle { row: 0, start_col: 4, end_col: 12, face: "hl-line" },
        BackgroundRectangle { row: 1, start_col: 4, end_col: 12, face: "hl-line" },
    ]);
    let backgrounds = background_rectangles_with_fake_cursors(&frame, &[FakeCursorRenderInput { window_id: 0, point: (0, 8), region: None }]);
    assert!(backgrounds.contains(&BackgroundRectangle { row: 1, start_col: 4, end_col: 5, face: "mc/cursor-face" }));
}

#[test]
fn absent_region_has_no_region_background_rectangles() {
    let bottom = bottom_area_layout(4, "", None);
    let frame = layout_frame_windows(10, 4, &bottom, vec![window([0, 0, 10, 3], "x", &["line"], (0, 0), 0, true, false)]);
    assert!(frame.windows[0].region.is_empty());
    assert!(background_rectangles(&frame).iter().all(|rectangle| rectangle.face != "region"));
}

#[test]
fn tab_region_uses_display_cell_columns() {
    let bottom = bottom_area_layout(5, "", None);
    let frame = layout_frame_windows(12, 5, &bottom, vec![WindowRenderInput {
        id: 1, edges: [0, 0, 12, 4], buffer_name: "x".into(), first_line: 0, line_count: 1,
        lines: vec!["ab\tc".into()], dired_decorations: vec![], face_runs: vec![],
        point: (0, 0), region: Some(((0, 0), (0, 3))), selected: true, modified: false,
    }]);
    assert_eq!(frame.windows[0].region, vec![RegionSegment { row: 0, start_col: 4, end_col: 8 }]);
}

#[test]
fn line_number_survives_tab_aware_horizontal_scroll() {
    let bottom = bottom_area_layout(5, "", None);
    let frame = layout_frame_windows(20, 5, &bottom, vec![WindowRenderInput {
        id: 1, edges: [0, 0, 20, 4], buffer_name: "x".into(), first_line: 0, line_count: 1,
        lines: vec!["ab\tc".into()], dired_decorations: vec![],
        face_runs: vec![
            omashu_emacs::render::FaceRun { line: usize::MAX, start: 0, end: 4, face: "__word_wrap_start".into() },
            omashu_emacs::render::FaceRun { line: 0, start: 0, end: 0, face: "__word_wrap_source:ab\tc".into() },
            omashu_emacs::render::FaceRun { line: 0, start: 0, end: 0, face: "__word_wrap_source_offset".into() },
        ],
        point: (0, 3), region: None, selected: true, modified: false,
    }]);
    assert!(frame.windows[0].line_numbers[0].is_some(), "the first visible wrapped row retains its line number");
}
