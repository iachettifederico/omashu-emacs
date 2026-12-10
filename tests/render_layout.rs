use my_emacs::{
    minibuffer::{CandidateLine, MinibufferView},
    render::{bottom_area_layout, cursor_cell, visible_top_line},
};

fn minibuffer(prompt: &str, input_start_column: usize, point_column: usize, candidates: &[(&str, bool)]) -> MinibufferView {
    MinibufferView {
        display_prompt: prompt.into(),
        input_start_column,
        point_column,
        candidates: candidates.iter().map(|(text, selected)| CandidateLine {
            text: (*text).into(),
            selected: *selected,
        }).collect(),
    }
}

#[test]
fn layout_uses_one_echo_row_without_a_minibuffer() {
    let layout = bottom_area_layout(8, "Saved", None);

    assert_eq!(layout.buffer_rows, 7);
    assert_eq!(layout.rows.iter().map(|row| row.text.as_str()).collect::<Vec<_>>(), ["Saved"]);
    assert!(layout.cursor.is_none());
}

#[test]
fn layout_places_the_minibuffer_cursor_inside_a_mid_input() {
    let view = minibuffer("Name: file", 6, 2, &[]);
    let layout = bottom_area_layout(8, "", Some(&view));

    assert_eq!(layout.buffer_rows, 7);
    assert_eq!(layout.rows.iter().map(|row| row.text.as_str()).collect::<Vec<_>>(), ["Name: file"]);
    assert_eq!(layout.cursor, Some((7, 8)));
}

#[test]
fn layout_shows_completion_rows_and_marks_the_selected_one() {
    let view = minibuffer("2    Pick: fi", 11, 2, &[("find-file", false), ("find-function", true)]);
    let layout = bottom_area_layout(9, "", Some(&view));

    assert_eq!(layout.buffer_rows, 6);
    assert_eq!(layout.rows.iter().map(|row| (row.text.as_str(), row.selected)).collect::<Vec<_>>(), [
        ("2    Pick: fi", false),
        ("find-file", false),
        ("find-function", true),
    ]);
}

#[test]
fn layout_limits_completion_to_ten_rows_around_the_selection() {
    let candidates = (0..12)
        .map(|index| (format!("candidate-{index}"), index == 11))
        .collect::<Vec<_>>();
    let view = MinibufferView {
        display_prompt: "12   Pick: ".into(),
        input_start_column: 11,
        point_column: 0,
        candidates: candidates.into_iter().map(|(text, selected)| CandidateLine { text, selected }).collect(),
    };
    let layout = bottom_area_layout(20, "", Some(&view));

    assert_eq!(layout.rows.len(), 11);
    assert_eq!(layout.rows[1].text, "candidate-2");
    assert_eq!(layout.rows[10].text, "candidate-11");
    assert!(layout.rows[10].selected);
}

#[test]
fn layout_keeps_a_zero_match_completion_to_its_prompt() {
    let view = minibuffer("0    Pick: zzz", 11, 3, &[]);
    let layout = bottom_area_layout(8, "", Some(&view));

    assert_eq!(layout.rows.len(), 1);
    assert_eq!(layout.rows[0].text, "0    Pick: zzz");
    assert_eq!(layout.cursor, Some((7, 14)));
}

#[test]
fn layout_appends_a_minibuffer_message_in_brackets() {
    let view = minibuffer("Save file?  (y or n) ", 21, 0, &[]);
    let layout = bottom_area_layout(8, "Please answer y or n", Some(&view));

    assert_eq!(layout.rows[0].text, "Save file?  (y or n)  [Please answer y or n]");
}

#[test]
fn layout_never_allocates_fewer_than_one_buffer_row() {
    let candidates = (0..10).map(|index| (format!("candidate-{index}"), false)).collect::<Vec<_>>();
    let view = MinibufferView {
        display_prompt: "10   Pick: ".into(),
        input_start_column: 11,
        point_column: 0,
        candidates: candidates.into_iter().map(|(text, selected)| CandidateLine { text, selected }).collect(),
    };
    let layout = bottom_area_layout(3, "", Some(&view));

    assert_eq!(layout.buffer_rows, 1);
    assert_eq!(layout.rows.len(), 2);
}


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

// L14 (user screenshot): with a short buffer the minibuffer was drawn right after the
// buffer text while the cursor and highlight used the bottom rows.
#[test]
fn screen_pads_short_buffers_so_the_minibuffer_sits_at_the_bottom() {
    use my_emacs::render::compose_screen_lines;
    let buffer_lines = vec!["one".to_owned(), "two".to_owned()];
    let bottom = vec!["2    Pick: ".to_owned(), "alpha".to_owned(), "beta".to_owned()];
    let screen = compose_screen_lines(buffer_lines, 6, &bottom);
    assert_eq!(screen.len(), 9);
    assert_eq!(&screen[..2], ["one", "two"]);
    assert!(screen[2..6].iter().all(String::is_empty), "blank rows fill the buffer area");
    assert_eq!(screen[6], "2    Pick: ", "the prompt row is the first row after the buffer area");
    assert_eq!(&screen[7..], ["alpha", "beta"]);
}

#[test]
fn screen_never_exceeds_the_buffer_area() {
    use my_emacs::render::compose_screen_lines;
    let buffer_lines = (0..10).map(|i| i.to_string()).collect::<Vec<_>>();
    let screen = compose_screen_lines(buffer_lines, 4, &["echo".to_owned()]);
    assert_eq!(screen, ["0", "1", "2", "3", "echo"]);
}

// L15 (user screenshot): the candidate highlight bled into the row below it, because the
// full-block glyph is taller than a line. Highlight and cursor are clipped to their cell.
#[test]
fn row_clip_rect_covers_exactly_one_line() {
    use my_emacs::render::cell_clip_rect;
    // padding 12, line height 24, scale 2.0, full-width row 3
    let (left, top, right, bottom) = cell_clip_rect(3, 0.0, None, 12.0, 24.0, 2.0, 800);
    assert_eq!((left, top, right, bottom), (0, 168, 800, 216));
    let (_, next_top, _, _) = cell_clip_rect(4, 0.0, None, 12.0, 24.0, 2.0, 800);
    assert_eq!(next_top, bottom, "consecutive rows touch but never overlap");
}

#[test]
fn cursor_clip_rect_covers_exactly_one_cell() {
    use my_emacs::render::cell_clip_rect;
    // row 0, column x = 12 + 5 * 10 logical px, one 10 px cell, scale 1.0
    let rect = cell_clip_rect(0, 62.0, Some(10.0), 12.0, 24.0, 1.0, 800);
    assert_eq!(rect, (62, 12, 72, 36));
}
