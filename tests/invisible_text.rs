use std::time::{Duration, Instant};

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::Key, mouse::{MouseEvent, MouseEventKind, MousePosition}, render::{bottom_area_layout, layout_frame_windows}};

fn org_buffer(text: &str) -> Buffer {
    let mut buffer = Buffer::new();
    buffer.set_mode_name("org-mode");
    buffer.insert_str(text);
    buffer.refresh_org_invisibility();
    buffer
}

#[test]
fn long_hidden_target_does_not_discard_visible_description() {
    let text = format!("[[https://example.test/{}][shown]]\nafter\n", "a".repeat(1024));
    let mut buffer = org_buffer(&text);
    buffer.set_point(0).unwrap();
    let editor = Editor::new(buffer).unwrap();
    let bottom = bottom_area_layout(8, "", None);
    let frame = layout_frame_windows(40, 8, &bottom, editor.render_window_inputs(40, bottom.buffer_rows));
    assert_eq!(frame.windows[0].rows[0], "shown");
    assert_eq!(frame.windows[0].rows[1], "after");
}

#[test]
fn cursor_at_hidden_prefix_start_paints_at_display_start() {
    let mut buffer = org_buffer("[[t][d]]");
    buffer.set_point(0).unwrap();
    let editor = Editor::new(buffer).unwrap();
    let bottom = bottom_area_layout(8, "", None);
    let frame = layout_frame_windows(40, 8, &bottom, editor.render_window_inputs(40, bottom.buffer_rows));
    let window = &frame.windows[0];
    assert_eq!(window.rows[0], "d");
    assert_eq!(window.cursor.map(|(row, column, _)| (row, column)), Some((window.edges[1], window.gutter_columns)));
}

#[test]
fn org_descriptive_links_render_their_description_only() {
    let buffer = org_buffer("before [[https://example.test/path][description]] after\n[[target]]\n");
    assert_eq!(buffer.visible_line_text(0), Some("before description after".into()));
    assert_eq!(buffer.visible_line_text(1), Some("target".into()));

    let editor = Editor::new(buffer).unwrap();
    let bottom = bottom_area_layout(8, "", None);
    let frame = layout_frame_windows(40, 8, &bottom, editor.render_window_inputs(40, bottom.buffer_rows));
    assert_eq!(frame.windows[0].rows[0], "before description after");
    assert_eq!(frame.windows[0].rows[1], "target");
}

#[test]
fn motion_skips_org_hidden_link_markup() {
    let buffer = org_buffer("[[target][description]]");
    let mut editor = Editor::new(buffer).unwrap();
    editor.goto_char(0).unwrap();
    editor.handle_key("C-f".parse::<Key>().unwrap());
    assert_eq!(editor.buffer().point_char_index(), 10);
    editor.handle_key("C-b".parse::<Key>().unwrap());
    assert_eq!(editor.buffer().point_char_index(), 0);
    editor.handle_key("C-e".parse::<Key>().unwrap());
    assert_eq!(editor.buffer().point_char_index(), 23);
}

#[test]
fn invisible_ranges_follow_edits_before_them_and_plain_buffers_stay_visible() {
    let mut buffer = org_buffer("[[target][description]]");
    buffer.set_point(0).unwrap();
    buffer.insert_str("prefix ");
    assert_eq!(buffer.visible_line_text(0), Some("prefix description".into()));

    let mut plain = Buffer::new();
    plain.insert_str("[[target][description]]");
    assert_eq!(plain.visible_line_text(0), Some("[[target][description]]".into()));
}

#[test]
fn tabs_before_hidden_markup_use_cell_columns() {
    let mut buffer = org_buffer("\t[[t][d]]");
    buffer.set_point(8).unwrap();
    let editor = Editor::new(buffer).unwrap();
    let bottom = bottom_area_layout(8, "", None);
    let frame = layout_frame_windows(40, 8, &bottom, editor.render_window_inputs(40, bottom.buffer_rows));
    let window = &frame.windows[0];
    assert_eq!(window.cursor.map(|(_, column, _)| column - window.gutter_columns), Some(3));
}

#[test]
fn org_link_cursor_and_region_use_projected_columns() {
    let mut buffer = org_buffer("x [[t][d]] y");
    buffer.set_mark_at(7).unwrap();
    buffer.set_point(8).unwrap();
    let editor = Editor::new(buffer).unwrap();
    let bottom = bottom_area_layout(8, "", None);
    let frame = layout_frame_windows(40, 8, &bottom, editor.render_window_inputs(40, bottom.buffer_rows));
    let window = &frame.windows[0];
    assert_eq!(window.rows[0], "x d y");
    assert_eq!(window.cursor.map(|(row, column, _)| (row, column)), Some((window.edges[1], window.gutter_columns + 3)));
    assert_eq!(window.region.iter().map(|s| (s.row, s.start_col, s.end_col)).collect::<Vec<_>>(), vec![(window.edges[1], window.edges[0] + window.gutter_columns + 2, window.edges[0] + window.gutter_columns + 3)]);
}

#[test]
fn word_motion_and_deletion_normalize_org_link_point() {
    let mut editor = Editor::new(org_buffer("a [[target][description]] z")).unwrap();
    editor.goto_char(0).unwrap();
    editor.handle_key("M-f".parse().unwrap());
    assert_eq!(editor.buffer().point_char_index(), 1);
    editor.handle_key("M-f".parse().unwrap());
    assert!(!editor.buffer().invisible_ranges().iter().any(|range| range.start < editor.buffer().point_char_index() && editor.buffer().point_char_index() < range.end));
    editor.handle_key("M-b".parse().unwrap());
    assert!(!editor.buffer().invisible_ranges().iter().any(|range| range.start < editor.buffer().point_char_index() && editor.buffer().point_char_index() < range.end));

    let mut editor = Editor::new(org_buffer("[[target][description]]")).unwrap();
    editor.goto_char(2).unwrap();
    editor.handle_key("DEL".parse().unwrap());
    assert!(!editor.buffer().invisible_ranges().iter().any(|range| range.start < editor.buffer().point_char_index() && editor.buffer().point_char_index() < range.end));
}

#[test]
fn undo_recomputes_org_link_ranges() {
    let mut editor = Editor::new(org_buffer("[[target][description]] and [[two][shown]]")).unwrap();
    editor.goto_char(0).unwrap();
    editor.run_command_by_name("kill-line").unwrap();
    assert_eq!(editor.buffer().visible_line_text(0), Some(String::new()));
    editor.run_command_by_name("undo-tree-undo").unwrap();
    assert_eq!(editor.buffer().visible_line_text(0), Some("description and shown".into()));

    editor.goto_char(0).unwrap();
    editor.handle_key("C-d".parse().unwrap());
    editor.run_command_by_name("undo-tree-undo").unwrap();
    assert_eq!(editor.buffer().visible_line_text(0), Some("description and shown".into()));
}

#[test]
fn mouse_hit_testing_uses_projected_wrapped_rows() {
    let mut editor = Editor::new(org_buffer("x [[target][d]] after-link-wrap")).unwrap();
    editor.set_frame_size(10, 6);
    // Displayed rows are "x d " / "after-" / ... behind a 4-column gutter: column 7 is text column 2, the
    // visible description `d` at source 12; the first cell of the continuation row is `a` at source 16.
    assert_eq!(editor.mouse_hit_test(MousePosition::cell(7, 1), true), Some(12));
    assert_eq!(editor.mouse_hit_test(MousePosition::cell(5, 2), true), Some(16));
    editor.handle_mouse(MouseEvent::new(MouseEventKind::Down, MousePosition::cell(7, 1), Default::default(), Duration::ZERO));
    editor.handle_mouse(MouseEvent::new(MouseEventKind::Up, MousePosition::cell(7, 1), Default::default(), Duration::from_millis(1)));
    assert_eq!(editor.buffer().point_char_index(), 12);
}

#[test]
fn hidden_logical_lines_do_not_consume_body_rows() {
    let mut buffer = Buffer::new();
    buffer.insert_str("one\nhide-a\nhide-b\nhide-c\ntwo\n");
    buffer.set_invisible_ranges(vec![
        omashu_emacs::invisible::InvisibleRange::new(4, 11),
        omashu_emacs::invisible::InvisibleRange::new(11, 18),
        omashu_emacs::invisible::InvisibleRange::new(18, 25),
    ]);
    let editor = Editor::new(buffer).unwrap();
    let bottom = bottom_area_layout(6, "", None);
    let frame = layout_frame_windows(30, 6, &bottom, editor.render_window_inputs(30, bottom.buffer_rows));
    assert_eq!(&frame.windows[0].rows[..2], ["one", "two"]);
}

#[test]
fn plain_render_input_and_layout_remain_identity() {
    let mut buffer = Buffer::new();
    buffer.insert_str("alpha\nbeta\n");
    buffer.set_mark_at(1).unwrap();
    buffer.set_point(4).unwrap();
    let editor = Editor::new(buffer).unwrap();
    let bottom = bottom_area_layout(8, "", None);
    let inputs = editor.render_window_inputs(20, bottom.buffer_rows);
    assert!(!inputs[0].face_runs.iter().any(|run| run.face.starts_with("__invisible_")), "plain render inputs carry no invisible metadata");
    let frame = layout_frame_windows(20, 8, &bottom, inputs);
    let window = &frame.windows[0];
    assert!(!window.face_runs.iter().any(|run| run.face.starts_with("__invisible_")), "plain layouts retain no projected-row metadata");
    assert_eq!(&window.rows[..2], ["alpha", "beta"]);
    assert_eq!(window.cursor.map(|(row, column, _)| (row, column)), Some((window.edges[1], window.gutter_columns + 4)));
    assert_eq!(window.region.iter().map(|s| (s.row, s.start_col, s.end_col)).collect::<Vec<_>>(), vec![(window.edges[1], window.gutter_columns + 1, window.gutter_columns + 4)]);
}

#[test]
fn multiple_cursors_normalize_and_paint_through_org_link_projection() {
    let mut buffer = org_buffer("[[t][word]] [[t][word]]");
    buffer.set_mark_at(5).unwrap();
    buffer.set_point(9).unwrap();
    let mut editor = Editor::new(buffer).unwrap();
    editor.handle_key("C-c".parse().unwrap());
    editor.handle_key("a".parse().unwrap());
    editor.handle_key("M-f".parse().unwrap());
    let cursors = editor.multiple_cursor_positions();
    assert_eq!(cursors.len(), 1);
    assert!(cursors.iter().all(|(point, _, _)| !editor.buffer().invisible_ranges().iter().any(|range| range.start < *point && *point < range.end)));
    assert!(!editor.buffer().invisible_ranges().iter().any(|range| range.start < editor.buffer().point_char_index() && editor.buffer().point_char_index() < range.end));

    let bottom = bottom_area_layout(8, "", None);
    let frame = layout_frame_windows(30, 8, &bottom, editor.render_window_inputs(30, bottom.buffer_rows));
    let rectangles = omashu_emacs::render::background_rectangles_with_fake_cursors(&frame, &editor.render_fake_cursors(&frame.windows));
    assert_eq!(rectangles.iter().filter(|rectangle| rectangle.face == "mc/cursor-face").count(), 1);
}

#[test]
fn hidden_link_target_uses_display_rows_for_visual_motion_and_scrolling() {
    let mut editor = Editor::new(org_buffer(&format!("[[https://example.test/{}][description]] displayed text that wraps across several visual lines after the description", "x".repeat(300)))).unwrap();
    editor.set_frame_size(44, 5);
    editor.goto_char(0).unwrap();
    let bottom = bottom_area_layout(5, "", None);
    let rendered = layout_frame_windows(44, 5, &bottom, editor.render_window_inputs(44, bottom.buffer_rows));
    let displayed_rows = rendered.windows[0].visible_rows.len();
    assert!(displayed_rows >= 2, "description and trailing text wrap at width 40");
    editor.handle_key("C-n".parse::<Key>().unwrap());
    assert_eq!(editor.visual_cursor_cell()[1], 1, "C-n steps to the second displayed row, not through hidden target source");
    let point = editor.buffer().point_char_index();
    let window = &layout_frame_windows(44, 5, &bottom, editor.render_window_inputs(44, bottom.buffer_rows)).windows[0];
    assert!(window.visible_rows.iter().any(|row| row.source_start <= point && point <= row.source_end), "scrolling keeps point in a rendered display row");
    editor.handle_key("C-p".parse::<Key>().unwrap());
    assert_eq!(editor.visual_cursor_cell()[1], 0);
}

fn assert_visible_point(editor: &Editor) {
    let point = editor.buffer().point_char_index();
    assert!(!editor.buffer().invisible_ranges().iter().any(|range| range.start < point && point < range.end), "point {point} remains in hidden markup");
}

#[test]
fn command_boundaries_normalize_undo_mouse_and_ruby_points() {
    let mut editor = Editor::new(org_buffer("[[target][description]]")).unwrap();
    editor.goto_char(2).unwrap();
    editor.handle_key("x".parse().unwrap());
    editor.run_command_by_name("undo-tree-undo").unwrap();
    assert_visible_point(&editor);

    editor.goto_char(0).unwrap();
    editor.handle_mouse_with_gutter(MouseEvent::new(MouseEventKind::Down, MousePosition::cell(1, 1), Default::default(), Duration::ZERO), false);
    editor.handle_mouse_with_gutter(MouseEvent::new(MouseEventKind::Up, MousePosition::cell(1, 1), Default::default(), Duration::from_millis(1)), false);
    assert_visible_point(&editor);

    editor.eval(r#"Editor.command(:hidden_point) { Editor::Buffer.goto(2) }"#, "invisible-text.rb");
    editor.run_command_by_name("hidden_point").unwrap();
    assert_visible_point(&editor);
}

#[test]
fn projected_scrolling_keeps_visible_lower_lines_in_place_and_reveals_upper_rows() {
    let mut editor = Editor::new(org_buffer(&(0..10).map(|line| format!("[[{line}][line-{line}]]\n")).collect::<String>())).unwrap();
    editor.set_frame_size(20, 6);
    let line_three = editor.buffer().line_start(3).unwrap();
    editor.goto_char(line_three).unwrap();
    editor.handle_key("C-n".parse::<Key>().unwrap());
    let before = editor.window_layout(20, 6)[0].top_line;
    editor.handle_key("C-n".parse::<Key>().unwrap());
    assert_eq!(editor.window_layout(20, 6)[0].top_line, before, "a visible lower projected line must not reset the window start");

    let mut editor = Editor::new(org_buffer(&format!("[[target][{}]]", "a".repeat(80)))).unwrap();
    editor.set_frame_size(12, 5);
    editor.goto_char(65).unwrap();
    editor.handle_key("C-f".parse::<Key>().unwrap());
    for _ in 0..4 { editor.handle_key("C-p".parse::<Key>().unwrap()); }
    let window = editor.window_layout(12, 5)[0].clone();
    assert!(window.wrap_row <= 3, "upward visual motion must scroll a preceding projected row into view: point {}, window {:?}", editor.buffer().point_char_index(), window);
}

#[test]
fn mouse_hits_description_after_a_long_hidden_link_target() {
    let mut editor = Editor::new(org_buffer(&format!("[[https://example.test/{}][shown]]", "a".repeat(1024)))).unwrap();
    editor.set_frame_size(20, 5);
    editor.handle_mouse(MouseEvent::new(MouseEventKind::Down, MousePosition::cell(5, 1), Default::default(), Duration::ZERO));
    editor.handle_mouse(MouseEvent::new(MouseEventKind::Up, MousePosition::cell(5, 1), Default::default(), Duration::from_millis(1)));
    assert_eq!(editor.buffer().point_char_index(), 1049, "clicking the rendered description maps through the full projected line");
}

#[test]
fn projected_visual_motion_keeps_goal_column_within_each_wrapped_row() {
    let mut editor = Editor::new(org_buffer("[[t][abcdefghijklmnop]]")).unwrap();
    editor.set_word_wrap_width(6);
    editor.goto_char(14).unwrap();
    assert_eq!(editor.visual_cursor_cell(), [3, 1]);
    editor.handle_key("C-n".parse::<Key>().unwrap());
    assert_eq!(editor.visual_cursor_cell(), [3, 2]);
}

#[test]
fn corfu_acceptance_normalizes_an_org_point() {
    let mut editor = Editor::new(org_buffer("alpha\n[[target][alp]]")).unwrap();
    editor.goto_char(19).unwrap();
    editor.handle_key("h".parse::<Key>().unwrap());
    let deadline = editor.next_deadline().expect("Corfu deadline");
    assert!(editor.tick(deadline));
    editor.handle_key("RET".parse::<Key>().unwrap());
    assert_visible_point(&editor);
}

#[test]
fn org_link_ranges_update_locally_and_self_inserts_scale() {
    let mut editor = Editor::new(org_buffer("before\n[[target][shown]]\nafter\nplain\n")).unwrap();
    editor.goto_char(7).unwrap();
    editor.handle_key("x".parse().unwrap());
    assert_eq!(editor.buffer().visible_line_text(1), Some("xshown".into()));
    editor.run_command_by_name("undo-tree-undo").unwrap();
    editor.goto_char(0).unwrap();
    editor.handle_key("x".parse().unwrap());
    assert_eq!(editor.buffer().visible_line_text(1), Some("shown".into()));
    editor.run_command_by_name("undo-tree-undo").unwrap();

    let mut buffer = org_buffer("plain\n");
    buffer.set_point(0).unwrap();
    buffer.insert_str("[[target][shown]]");
    assert_eq!(buffer.visible_line_text(0), Some("shownplain".into()));
    buffer.delete_range(0, 17).unwrap();
    assert_eq!(buffer.visible_line_text(0), Some("plain".into()));

    let text = (0..20_000).map(|line| if line % 10 == 0 { "[[target][shown]]\n" } else { "ordinary text\n" }).collect::<String>();
    let mut editor = Editor::new(org_buffer(&text)).unwrap();
    editor.goto_char(text.len() / 2).unwrap();
    let started = Instant::now();
    for _ in 0..200 { editor.handle_key("x".parse().unwrap()); }
    assert!(started.elapsed() < Duration::from_secs(1), "200 middle self-inserts took {:?}", started.elapsed());
}

/// C-n keeps the screen column from every wrapped row of a projected line with tabs: the goal is measured from the
/// wrapped row's own start (tabs expand from that row's column zero), never from the logical line.
#[test]
fn projected_visual_goal_keeps_screen_column_across_tabbed_rows() {
    let description = "ab\tc de\tfg hi\tjk lm\tno pq\trs tu\tvw";
    for width in [5, 6, 7] {
        let text = format!("[[t][{description}]]");
        let first = 5;
        for offset in 0..description.chars().count() {
            let mut editor = Editor::new(org_buffer(&text)).unwrap();
            editor.set_word_wrap_width(width);
            editor.goto_char(first + offset).unwrap();
            let [column, row] = editor.visual_cursor_cell();
            editor.handle_key("C-n".parse::<Key>().unwrap());
            let [new_column, new_row] = editor.visual_cursor_cell();
            if new_row != row + 1 { continue; }
            let last_row = { let mut end = Editor::new(org_buffer(&text)).unwrap(); end.set_word_wrap_width(width); end.goto_char(first + description.chars().count()).unwrap(); end.visual_cursor_cell()[1] };
            if new_row == last_row { continue; }
            assert!(new_column.abs_diff(column) <= 1, "width {width}, offset {offset}: column {column} on row {row} became {new_column}");
        }
    }
}
