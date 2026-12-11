use my_emacs::{
    minibuffer::{CandidateLine, MinibufferView},
    render::{bottom_area_layout, layout_frame_windows, CursorStyle, WindowRenderInput},
};

fn window(
    edges: [usize; 4], buffer_name: &str, lines: &[&str], point: (usize, usize), top_line: usize, selected: bool, modified: bool,
) -> WindowRenderInput {
    WindowRenderInput {
        id: edges[0] + edges[1] * 100,
        edges,
        buffer_name: buffer_name.into(),
        lines: lines.iter().map(|line| (*line).into()).collect(),
        point,
        top_line,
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
    assert_eq!(rendered.cursor, Some((1, 0, CursorStyle::Filled)));
}

#[test]
fn side_by_side_windows_reserve_the_left_divider_and_clip_text_to_their_columns() {
    let bottom = bottom_area_layout(8, "", None);
    let frame = layout_frame_windows(10, 8, &bottom, vec![
        window([0, 1, 5, 7], "left", &["abcdefgh"], (0, 3), 0, true, false),
        window([5, 1, 10, 7], "right", &["uvwxyz"], (0, 0), 0, false, true),
    ]);

    assert_eq!(frame.windows[0].text_columns, 4);
    assert_eq!(frame.windows[0].rows[0], "abcd");
    assert_eq!(frame.dividers, vec![(4, 1, 7)]);
    assert_eq!(frame.windows[1].text_columns, 5);
    assert_eq!(frame.windows[1].rows[0], "uvwxy");
    assert_eq!(frame.windows[0].cursor, Some((1, 3, CursorStyle::Filled)));
    assert_eq!(frame.windows[1].cursor, Some((1, 0, CursorStyle::Hollow)));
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
        candidates: vec![CandidateLine { text: "one".into(), selected: true }, CandidateLine { text: "two".into(), selected: false }],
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
        WindowRenderInput { id: 1, edges: [0, 1, 20, 6], buffer_name: "same".into(), lines: lines.clone(), point: (10, 0), top_line: 0, selected: true, modified: false },
        WindowRenderInput { id: 2, edges: [0, 6, 20, 11], buffer_name: "same".into(), lines, point: (1, 0), top_line: 0, selected: false, modified: false },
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
    use my_emacs::render::cell_rect;
    let (_, top, _, bottom) = cell_rect(3..4, 0..80, 10.0);
    let (_, next_top, _, _) = cell_rect(4..5, 0..80, 10.0);
    assert_eq!(next_top, bottom, "consecutive rows touch but never overlap");
    let (_, two_top, _, two_bottom) = cell_rect(3..5, 0..80, 10.0);
    assert_eq!(two_bottom - two_top, 2.0 * (bottom - top));
    let (left, _, right, _) = cell_rect(0..1, 5..6, 10.0);
    assert_eq!(right - left, 10.0, "one cell wide");
}
