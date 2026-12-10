use my_emacs::render::{cursor_cell, visible_top_line};

#[test]
fn leaves_top_unchanged_when_point_is_visible() {
    assert_eq!(visible_top_line(5, 20, 7, 9), 7);
}

#[test]
fn scrolls_just_enough_when_point_moves_below_or_above_window() {
    assert_eq!(visible_top_line(5, 20, 7, 12), 8);
    assert_eq!(visible_top_line(5, 20, 7, 6), 6);
}

#[test]
fn recenters_a_point_that_jumps_far_outside_the_window() {
    assert_eq!(visible_top_line(5, 30, 7, 18), 16);
    assert_eq!(visible_top_line(5, 30, 12, 1), 0);
}

#[test]
fn handles_short_and_empty_buffers_without_scrolling() {
    assert_eq!(visible_top_line(8, 3, 1, 2), 0);
    assert_eq!(visible_top_line(8, 0, 0, 0), 0);
}

#[test]
fn reports_cursor_cell_for_multibyte_text_and_a_final_line_without_newline() {
    // Columns intentionally count Unicode scalar values, not display widths, for T5.
    assert_eq!(cursor_cell(2, 5, 3, 6), (3, 3));
}
