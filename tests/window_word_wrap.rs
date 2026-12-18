mod support;

use std::{fs, time::{Duration, Instant}};

use serde_json::Value;
use support::window_harness::Harness;
use omashu_emacs::{
    buffer::Buffer,
    editor::Editor,
    keys::Modifiers,
    mouse::{MousePosition, WheelDirection, WheelEvent},
    render::{bottom_area_layout, layout_frame_windows},
    wrap::WrapLayout,
};

fn theme_background(face: &str) -> [u8; 4] {
    let theme: Value = serde_json::from_str(include_str!("../fixtures/theme.json")).unwrap();
    let color = theme["faces"][face]["background"].as_str().unwrap();
    let hex = color.strip_prefix('#').unwrap();
    [u8::from_str_radix(&hex[0..2], 16).unwrap(), u8::from_str_radix(&hex[2..4], 16).unwrap(), u8::from_str_radix(&hex[4..6], 16).unwrap(), 0xff]
}

fn editor(text: &str) -> Editor {
    let mut buffer = Buffer::new();
    buffer.insert_str(text);
    Editor::new(buffer).unwrap()
}

#[test]
fn split_keeps_origin_when_inherited_point_is_inside_new_body() {
    let mut editor = editor(&"aa\n".repeat(5));
    editor.set_frame_size(80, 24);
    editor.run_command_by_name("split-window-right").unwrap();
    let selected = editor.window_layout(80, 24).into_iter().find(|window| window.selected).unwrap();
    assert_eq!(selected.top_line, 0);
}

#[test]
fn split_scrolls_when_inherited_point_is_outside_new_body() {
    let mut editor = editor(&"aa\n".repeat(30));
    editor.set_frame_size(80, 24);
    editor.run_command_by_name("split-window-right").unwrap();
    let selected = editor.window_layout(80, 24).into_iter().find(|window| window.selected).unwrap();
    assert_eq!(selected.top_line, 30);
    let bottom = bottom_area_layout(24, "", None);
    let frame = layout_frame_windows(80, 24, &bottom, editor.render_window_inputs(80, bottom.buffer_rows));
    let drawn = frame.windows.iter().find(|window| window.id == selected.id).unwrap();
    assert_eq!(drawn.visible_rows.first().map(|row| row.source_line), Some(30));
}

#[test]
fn render_inputs_expand_a_long_logical_line_into_screen_rows() {
    let editor = editor("abcdefghijklmnopqrst");
    let bottom = bottom_area_layout(8, "", None);
    let frame = layout_frame_windows(20, 8, &bottom, editor.render_window_inputs(20, bottom.buffer_rows));
    let window = &frame.windows[0];
    assert_eq!(window.text_columns, 16);
    assert_eq!(&window.rows[..2], ["abcdefghijklmnop", "qrst"]);
    assert_eq!(window.line_numbers[0].as_ref().map(|number| number.text.as_str()), Some("  1 "));
    assert_eq!(window.line_numbers[1], None, "continuation rows have no number");
}

#[test]
fn mouse_and_wheel_use_wrapped_screen_rows() {
    let mut editor = editor("abcdefghijklmnopqrst\nsecond");
    editor.set_frame_size(20, 8);
    // The continuation row is frame row two after the hidden menu row.
    assert_eq!(editor.mouse_hit_test(MousePosition::cell(7, 2), true), Some(18));

    editor.handle_wheel(WheelEvent::new(WheelDirection::Down, MousePosition::cell(10, 1), Modifiers::default(), Duration::ZERO));
    assert_eq!(editor.window_scroll_offsets(20, 8)[0].1, 16, "one wheel notch advances one screen row");
}

#[test]
fn wheel_motion_on_a_megabyte_wrapped_line_is_bounded_and_returns_to_origin() {
    let mut editor = editor(&"x".repeat(1_000_000));
    editor.set_frame_size(80, 30);
    let origin = editor.window_scroll_offsets(80, 30);
    let event = |direction| WheelEvent::new(direction, MousePosition::cell(10, 1), Modifiers::default(), Duration::ZERO);

    let started = Instant::now();
    editor.handle_wheel(event(WheelDirection::Down));
    assert!(started.elapsed() < Duration::from_millis(1_500), "first deep wheel event took {:?}", started.elapsed());

    let started = Instant::now();
    for _ in 0..19 { editor.handle_wheel(event(WheelDirection::Down)); }
    for _ in 0..20 { editor.handle_wheel(event(WheelDirection::Up)); }
    assert!(started.elapsed() < Duration::from_millis(50), "warm wheel events took {:?}", started.elapsed());
    assert_eq!(editor.window_scroll_offsets(80, 30), origin);
}

#[test]
fn cursor_visibility_and_window_start_follow_wrapped_screen_rows_after_resize() {
    let mut editor = editor("one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen");
    editor.set_frame_size(20, 8);
    for _ in 0..6 { editor.handle_key("C-n".parse().unwrap()); }
    assert_eq!(editor.window_layout(20, 8)[0].wrap_row, 1, "moving below the last body row scrolls one wrapped row");

    editor.set_frame_size(12, 8);
    let bottom = bottom_area_layout(8, "", None);
    let frame = layout_frame_windows(12, 8, &bottom, editor.render_window_inputs(12, bottom.buffer_rows));
    let window = &frame.windows[0];
    let (cursor_row, _, _) = window.cursor.expect("resized viewport retains point");
    assert!(cursor_row < window.mode_line_row, "cursor remains in the resized body");
    let start = editor.window_layout(12, 8)[0].clone();
    assert!(start.wrap_row < WrapLayout::new("one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen", 8).rows().len(), "retained wrapped-row offset is clamped to the new line layout");
}

#[test]
fn one_megabyte_unbroken_line_renders_in_visible_row_time() {
    let mut editor = editor(&"x".repeat(1_000_000));
    editor.set_frame_size(80, 30);
    let bottom = bottom_area_layout(30, "", None);
    let started = Instant::now();
    let frame = layout_frame_windows(80, 30, &bottom, editor.render_window_inputs(80, bottom.buffer_rows));
    assert!(frame.windows[0].rows.len() > 1);
    assert!(started.elapsed().as_secs_f64() < 0.05, "visible-row render took {:?}", started.elapsed());
}

#[test]
fn deep_point_in_one_megabyte_unbroken_line_renders_in_visible_row_time() {
    let mut editor = editor(&"x".repeat(1_000_000));
    editor.set_frame_size(80, 30);
    editor.goto_char(1_000_000).unwrap();
    let bottom = bottom_area_layout(30, "", None);
    let started = Instant::now();
    let frame = layout_frame_windows(80, 30, &bottom, editor.render_window_inputs(80, bottom.buffer_rows));
    assert!(frame.windows[0].cursor.is_some());
    assert!(started.elapsed().as_secs_f64() < 0.05, "deep-point visible-row render took {:?}", started.elapsed());
}

#[test]
fn redraw_preserves_wrapped_window_start() {
    let mut editor = editor("abcdefghijklmnopqrst\nsecond");
    editor.set_frame_size(20, 8);
    editor.handle_wheel(WheelEvent::new(WheelDirection::Down, MousePosition::cell(10, 1), Modifiers::default(), Duration::ZERO));
    let before = editor.window_scroll_offsets(20, 8);
    let bottom = bottom_area_layout(8, "", None);
    let frame = layout_frame_windows(20, 8, &bottom, editor.render_window_inputs(20, bottom.buffer_rows));
    editor.save_window_top_lines(&frame.windows);
    assert_eq!(editor.window_scroll_offsets(20, 8), before);
}

#[test]
fn long_wrapped_line_keeps_point_visible() {
    let mut editor = editor(&"x".repeat(200));
    editor.set_frame_size(24, 7);
    editor.goto_char(200).unwrap();
    let bottom = bottom_area_layout(7, "", None);
    let frame = layout_frame_windows(24, 7, &bottom, editor.render_window_inputs(24, bottom.buffer_rows));
    assert!(frame.windows[0].cursor.is_some(), "deep wrapped point is drawn in the body");
}

#[test]
fn redraw_retains_exact_source_start() {
    let mut editor = editor(&"x".repeat(200));
    editor.set_frame_size(24, 7);
    editor.goto_char(173).unwrap();
    let bottom = bottom_area_layout(7, "", None);
    let first = layout_frame_windows(24, 7, &bottom, editor.render_window_inputs(24, bottom.buffer_rows));
    let source_start = first.windows[0].visible_rows[0].source_start;
    editor.save_window_top_lines(&first.windows);
    let second = layout_frame_windows(24, 7, &bottom, editor.render_window_inputs(24, bottom.buffer_rows));
    assert_eq!(second.windows[0].visible_rows[0].source_start, source_start);
}

#[test]
fn click_uses_retained_source_start() {
    let mut editor = editor(&"x".repeat(200));
    editor.set_frame_size(24, 7);
    editor.goto_char(173).unwrap();
    let bottom = bottom_area_layout(7, "", None);
    let frame = layout_frame_windows(24, 7, &bottom, editor.render_window_inputs(24, bottom.buffer_rows));
    let source_start = frame.windows[0].visible_rows[0].source_start;
    assert_eq!(editor.mouse_hit_test(MousePosition::cell(5, 1), true), Some(source_start));
}

#[test]
fn hscroll_keeps_first_row_line_number() {
    let mut editor = editor("abcdef");
    editor.set_frame_size(24, 7);
    editor.handle_wheel(WheelEvent::new(WheelDirection::Down, MousePosition::cell(10, 1), Modifiers { shift: true, ..Modifiers::default() }, Duration::ZERO));
    let bottom = bottom_area_layout(7, "", None);
    let frame = layout_frame_windows(24, 7, &bottom, editor.render_window_inputs(24, bottom.buffer_rows));
    assert!(frame.windows[0].line_numbers[0].is_some());
}

#[test]
fn hscroll_inside_leading_tab_keeps_line_number() {
    let mut editor = editor("\ta");
    editor.set_frame_size(24, 7);
    editor.handle_wheel(WheelEvent::new(WheelDirection::Down, MousePosition::cell(10, 1), Modifiers { shift: true, ..Modifiers::default() }, Duration::ZERO));
    let bottom = bottom_area_layout(7, "", None);
    let frame = layout_frame_windows(24, 7, &bottom, editor.render_window_inputs(24, bottom.buffer_rows));
    assert!(frame.windows[0].line_numbers[0].is_some());
}

#[test]
fn render_suffix_retains_overlong_token_state() {
    let mut editor = editor(&format!("{}   tail", "x".repeat(17)));
    editor.set_frame_size(12, 5);
    let bottom = bottom_area_layout(5, "", None);
    let render = |editor: &mut Editor| layout_frame_windows(12, 5, &bottom, editor.render_window_inputs(12, bottom.buffer_rows));
    // Whole-line layout: 0..8, 8..16, 16..20 ("x" plus its three spaces), 20..24 ("tail").
    // Scroll until the retained start is 16, inside the overlong token.
    let mut frame = render(&mut editor);
    for _ in 0..4 {
        if frame.windows[0].visible_rows[0].source_start == 16 { break; }
        editor.handle_wheel(WheelEvent::new(WheelDirection::Down, MousePosition::cell(5, 1), Modifiers::default(), Duration::ZERO));
        editor.save_window_top_lines(&frame.windows);
        frame = render(&mut editor);
    }
    assert_eq!(frame.windows[0].visible_rows[0].source_start, 16, "the wheel reaches the row inside the overlong token");
    assert_eq!(frame.windows[0].visible_rows.iter().take(2).map(|row| (row.source_start, row.source_end)).collect::<Vec<_>>(), vec![(16, 20), (20, 24)]);
}

#[test]
fn wheel_round_trip_from_last_wrapped_row_preserves_source() {
    let mut editor = editor("abcdefghijkl");
    editor.set_frame_size(8, 7);
    let event = |direction| WheelEvent::new(direction, MousePosition::cell(5, 1), Modifiers::default(), Duration::ZERO);
    editor.handle_wheel(event(WheelDirection::Down));
    let before = editor.window_scroll_offsets(8, 7)[0].1;
    editor.handle_wheel(event(WheelDirection::Down));
    editor.handle_wheel(event(WheelDirection::Up));
    assert_eq!(editor.window_scroll_offsets(8, 7)[0].1, before);
}

#[test]
fn deep_goto_wheel_round_trip_preserves_source() {
    let mut editor = editor(&"x".repeat(200));
    editor.set_frame_size(24, 7);
    editor.goto_char(173).unwrap();
    let event = |direction| WheelEvent::new(direction, MousePosition::cell(10, 1), Modifiers::default(), Duration::ZERO);
    let before = editor.window_scroll_offsets(24, 7)[0].1;
    editor.handle_wheel(event(WheelDirection::Down));
    editor.handle_wheel(event(WheelDirection::Up));
    assert_eq!(editor.window_scroll_offsets(24, 7)[0].1, before);
}


#[test]
#[ignore = "requires Wayland, GPU, and Hyprland workspace 2"]
fn actual_window_registers_ruby_commands_and_translates_hyper_keys() {
    let directory = tempfile::tempdir().unwrap();
    let ruby = directory.path().join("path.rb");
    fs::write(&ruby, "foo/bar").unwrap();
    let mut harness = Harness::launch(&ruby).unwrap();

    // Like Emacs, the symbol at point stops at `/`, so convert the whole path through the region.
    harness.press("C-SPC C-e H-o n").unwrap();
    harness.wait_idle().unwrap();
    assert_eq!(harness.state().unwrap().contents, "Foo::Bar");

    harness.press("H-D p").unwrap();
    harness.wait_idle().unwrap();
    assert!(harness.state().unwrap().echo_message.starts_with("Copied: "));

    harness.press("C-x C-w").unwrap();
    harness.wait_idle().unwrap();
    let scratch = harness.state().unwrap();
    assert_eq!(scratch.buffer, "*scratch*");
    assert_eq!(scratch.contents, omashu_emacs::buffer::INITIAL_SCRATCH_MESSAGE);
    harness.type_text("1 + 2").unwrap();
    harness.press("C-x C-e").unwrap();
    harness.wait_idle().unwrap();
    assert_eq!(harness.state().unwrap().echo_message, "3");
    harness.press("C-j").unwrap();
    harness.wait_idle().unwrap();
    assert!(harness.state().unwrap().contents.contains("# => 3"));

    harness.press("M-x").unwrap();
    harness.type_text("copy-file").unwrap();
    harness.wait_idle().unwrap();
    let command_prompt = harness.state().unwrap();
    assert!(command_prompt.minibuffer_candidates.contains(&"fiachetti/copy-file-path".to_owned()));
    assert!(command_prompt.minibuffer_candidates.contains(&"fiachetti/copy-file-name".to_owned()));
}

#[test]
#[ignore = "requires Wayland, GPU, and Hyprland workspace 2"]
fn actual_window_clips_wrapped_text_at_fractional_widths() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("fractional-wrap.txt");
    fs::write(&file, format!("ab\t{}", "continuation ".repeat(20))).unwrap();
    let background = theme_background("default");

    // 656 places the final cell on a fractional physical boundary; 664 is an
    // integral-cell control width.  Neither may paint the fixed right margin.
    for width in [656, 664] {
        let screenshot = directory.path().join(format!("fractional-wrap-{width}.png"));
        let mut harness = Harness::launch_sized(&file, width, 650).unwrap();
        harness.press("C-n").unwrap();
        harness.wait_idle().unwrap();
        let state = harness.screenshot_with_state(&screenshot).unwrap();
        let image = harness.screenshot_image(&screenshot).unwrap();
        assert_eq!(
            (image.width(), image.height()),
            (state.window_width, state.window_height),
            "screenshot size differs from reported state at requested width {width}",
        );
        let cursor_row_top = state.cursor.y.saturating_sub(state.cell_height as u32);
        let non_cursor_row_top = cursor_row_top.saturating_sub(state.cell_height as u32);
        let right = state.window_width.saturating_sub(12);
        for (label, top) in [("cursor", cursor_row_top), ("non-cursor", non_cursor_row_top)] {
            let bottom = (top + state.cell_height as u32).min(state.window_height);
            for x in right..state.window_width {
                for y in top..bottom {
                    assert_eq!(
                        harness.pixel(&screenshot, x, y).unwrap(),
                        background,
                        "{label} row padding pixel ({x}, {y}) differs at requested width {width}; actual width {}, cell width {}, columns {}",
                        state.window_width,
                        state.cell_width,
                        ((state.window_width.saturating_sub(24)) as f32 / state.cell_width).floor(),
                    );
                }
            }
        }
    }
}

#[test]
#[ignore = "requires Wayland, GPU, and Hyprland workspace 2"]
fn actual_window_wraps_continuations_and_draws_two_cell_tabs() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("word-wrap.txt");
    fs::write(&file, format!("ab\t{}", "continuation ".repeat(20))).unwrap();
    let screenshot = directory.path().join("word-wrap.png");
    let mut harness = Harness::launch(&file).unwrap();

    harness.press("C-n").unwrap();
    harness.wait_idle().unwrap();
    let continuation = harness.screenshot_with_state(&screenshot).unwrap();
    assert!(continuation.point > 0, "C-n moves to the wrapped continuation");
    let continuation_row = ((continuation.cursor.y.saturating_sub(13) as f32) / continuation.cell_height).floor() as u32;
    assert_eq!(continuation_row, 1, "C-n places point on body screen row 1");
    let image = harness.screenshot_image(&screenshot).unwrap();
    assert_eq!(
        (image.width(), image.height()),
        (continuation.window_width, continuation.window_height),
        "screenshot size differs from reported state",
    );
    let background = theme_background("default");
    let row_top = continuation.cursor.y.saturating_sub(continuation.cell_height as u32);
    let row_bottom = (row_top + continuation.cell_height as u32).min(continuation.window_height);
    assert!(harness.rectangle_has_non_background(&screenshot, 12, row_top, continuation.window_width.saturating_sub(12), row_bottom, background).unwrap(), "continuation row contains drawn text pixels");
    assert!(!harness.rectangle_has_non_background(&screenshot, continuation.window_width.saturating_sub(12), row_top, continuation.window_width, row_bottom, background).unwrap(), "right padding strip has no overflowing text pixels");

    harness.press("C-p C-f C-f C-f").unwrap();
    harness.wait_idle().unwrap();
    let tab = harness.state().unwrap();
    let cursor_column = ((tab.cursor.x.saturating_sub(13) as f32) / tab.cell_width).floor() as u32;
    assert_eq!(cursor_column, 8, "tab advances from logical column 2 to display column 4");
}
