use glyphon::FontSystem;
use omashu_emacs::{
    dired::{EntryKind, LineDecoration},
    render::{background_rectangles, dired_display_layout, glyph_x_with_icon_prefix, layout_frame_windows, line_number_display_width, measure_cell_width, nerd_icon_font_size, BottomAreaLayout, WindowRenderInput},
};

// Emacs 31.1 terminal-frame oracle, with `display-line-numbers-type` = t,
// `display-line-numbers-width` = nil, and `display-line-numbers-grow-only` = nil:
//
// (progn (require 'display-line-numbers)
//        (set-frame-size (selected-frame) 80 24)
//        (switch-to-buffer buffer) (display-line-numbers-mode 1)
//        (goto-char (point-max)) (recenter 0) (redisplay t)
//        (line-number-display-width))
//
// `line-number-display-width` excludes the two padding columns.  Emacs shows
// one leading padding space, a right-aligned number, then one space before text.
fn input(edges: [usize; 4], lines: &[&str], point: (usize, usize), selected: bool) -> WindowRenderInput {
    WindowRenderInput {
        id: edges[0], edges, buffer_name: "numbers".into(), first_line: 0,
        line_count: lines.len(), lines: lines.iter().map(|line| (*line).into()).collect(),
        dired_decorations: vec![None; lines.len()], face_runs: vec![], point, region: None, selected, modified: false,
    }
}

#[test]
fn emacs_line_number_gutter_width_tracks_largest_visible_line() {
    // Observed `(line-number-display-width)` / total gutter columns:
    // 9 -> 2 / 4; 10 -> 2 / 4; 99 -> 3 / 5; 100 -> 3 / 5; 1000 -> 4 / 6.
    for (lines, number_columns, gutter_columns) in [(9, 2, 4), (10, 2, 4), (99, 3, 5), (100, 3, 5), (1000, 4, 6)] {
        assert_eq!(line_number_display_width(lines), number_columns, "{lines} lines");
        let frame = layout_frame_windows(20, 4, &BottomAreaLayout { buffer_rows: 4, rows: vec![], cursor: None }, vec![input([0, 0, 20, 4], &["x"], (0, 0), true)]);
        assert_eq!(frame.windows[0].gutter_columns, 4, "one visible line reserves Emacs's two number columns plus two padding columns");
        assert_eq!(number_columns + 2, gutter_columns);
    }
}

#[test]
fn split_windows_measure_their_own_visible_number_gutters_and_offset_text_geometry() {
    let bottom = BottomAreaLayout { buffer_rows: 8, rows: vec![], cursor: None };
    let left_lines = (0..9).map(|_| "left").collect::<Vec<_>>();
    let right_lines = (0..100).map(|_| "right").collect::<Vec<_>>();
    let mut right = input([10, 0, 20, 8], &right_lines[93..], (99, 1), false);
    right.first_line = 93;
    right.line_count = 100;
    let frame = layout_frame_windows(20, 8, &bottom, vec![
        input([0, 0, 10, 8], &left_lines, (4, 1), true), right,
    ]);
    assert_eq!(frame.windows[0].gutter_columns, 4);
    assert_eq!(frame.windows[1].gutter_columns, 5);
    assert_eq!(frame.windows[0].cursor, Some((4, 5, omashu_emacs::render::CursorStyle::Filled)));
    assert_eq!(frame.windows[1].cursor, Some((6, 6, omashu_emacs::render::CursorStyle::Hollow)));
    assert_eq!(frame.windows[0].line_numbers[4].as_ref().unwrap().text, "  5 ");
    assert_eq!(frame.windows[0].line_numbers[4].as_ref().unwrap().face, "line-number-current-line");
    assert_eq!(frame.windows[1].line_numbers[6].as_ref().unwrap().face, "line-number-current-line", "each window uses its own point line");
    assert_eq!(frame.windows[0].rows[0], "left");
    assert_eq!(frame.windows[0].text_columns, 5, "divider and gutter leave text columns");
}

#[test]
fn gutter_offsets_region_dired_icon_highlights_and_hl_line_but_not_mode_line() {
    let decoration = LineDecoration { kind: EntryKind::Regular, icon: omashu_emacs::icons::DiredIcon::Regular, mark: ' ', mode: "-rw-r--r--".into(), details: None, name: 2..7 };
    let mut window = input([0, 1, 12, 7], &["  file", "abcdef"], (0, 2), true);
    window.dired_decorations = vec![Some(decoration), None];
    window.region = Some(((1, 1), (1, 4)));
    let frame = layout_frame_windows(12, 7, &BottomAreaLayout { buffer_rows: 7, rows: vec![], cursor: None }, vec![window]);
    let layout = &frame.windows[0];
    assert_eq!(layout.gutter_columns, 4);
    assert_eq!(layout.cursor, Some((1, 6, omashu_emacs::render::CursorStyle::Filled)));
    assert_eq!(layout.region[0].start_col, 5);
    assert_eq!(layout.region[0].end_col, 8);
    assert_eq!(dired_display_layout(&layout.rows[0], layout.dired_decorations[0].as_ref(), true, layout.edges[0] + layout.gutter_columns).icon_column, Some(6));
    let rectangles = background_rectangles(&frame);
    assert!(rectangles.contains(&omashu_emacs::render::BackgroundRectangle { row: 1, start_col: 4, end_col: 12, face: "hl-line" }), "Emacs hl-line begins after the number gutter");
    assert!(rectangles.contains(&omashu_emacs::render::BackgroundRectangle { row: 2, start_col: 5, end_col: 8, face: "region" }));
    assert!(!rectangles.iter().any(|rectangle| rectangle.face == "hl-line" && rectangle.start_col < 4));
    assert_eq!(layout.rows.last().unwrap(), " numbers  --", "mode line retains the full window width and no gutter");
}

#[test]
fn gutter_clips_long_text_and_keeps_icon_glyphs_on_the_frame_grid() {
    let bottom = BottomAreaLayout { buffer_rows: 4, rows: vec![], cursor: None };
    let frame = layout_frame_windows(8, 4, &bottom, vec![input([0, 0, 8, 4], &["abcdefgh"], (0, 0), true)]);
    let layout = &frame.windows[0];
    assert_eq!(layout.gutter_columns, 4);
    assert_eq!(layout.text_columns, 4);
    assert_eq!(layout.rows[0], "abcd");

    // The scaled Nerd icon is exactly two cells (icon + following space), so the
    // frame x coordinate includes both the three-cell gutter and that prefix.
    let mut fonts = FontSystem::new();
    let cell = measure_cell_width(&mut fonts);
    if let Some(icon_size) = nerd_icon_font_size(&mut fonts, '\u{f15c}') {
        let x = 4.0 * cell + glyph_x_with_icon_prefix(&mut fonts, '\u{f15c}', "file", icon_size, 0);
        assert!((x - 6.0 * cell).abs() < 0.5, "gutter + icon glyph x stays on the cell grid");
    }
}
