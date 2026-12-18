use omashu_emacs::{
    buffer::Buffer,
    editor::Editor,
    render::{region_segments, RegionSegment},
};

#[test]
fn region_layout_covers_single_and_multiple_lines() {
    assert_eq!(
        region_segments((3, 2), (3, 5), 0, &[8, 8, 8, 8]),
        vec![RegionSegment { row: 3, start_col: 2, end_col: 5 }],
    );
    assert_eq!(
        region_segments((1, 2), (3, 1), 1, &[5, 6, 7]),
        vec![
            RegionSegment { row: 0, start_col: 2, end_col: 5 },
            RegionSegment { row: 1, start_col: 0, end_col: 6 },
            RegionSegment { row: 2, start_col: 0, end_col: 1 },
        ],
    );
}

#[test]
fn region_layout_clips_to_visible_rows_and_omits_empty_regions() {
    assert_eq!(
        region_segments((1, 2), (5, 1), 2, &[4, 4]),
        vec![
            RegionSegment { row: 0, start_col: 0, end_col: 4 },
            RegionSegment { row: 1, start_col: 0, end_col: 4 },
        ],
    );
    assert!(region_segments((2, 3), (2, 3), 0, &[5, 5, 5]).is_empty());
}

#[test]
fn editor_supplies_the_active_region_only_for_its_selected_window() {
    let mut buffer = Buffer::new();
    buffer.insert_str("abcdef");
    buffer.set_mark_at(1).unwrap();
    buffer.set_point(4).unwrap();
    let editor = Editor::new(buffer).unwrap();

    let input = editor.render_window_inputs(20, 8).pop().unwrap();
    assert_eq!(input.region, Some(((0, 1), (0, 4))));
    assert!(input.selected);
}
