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
