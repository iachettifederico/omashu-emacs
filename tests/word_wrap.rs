use std::time::{Duration, Instant};

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::Key};
use serde::Deserialize;

#[derive(Deserialize)]
struct Fixture {
    name: String,
    snapshots: Vec<Snapshot>,
}

#[derive(Deserialize)]
struct Snapshot {
    label: String,
    contents: String,
    window_body_width: usize,
    point_posn_col_row: [isize; 2],
    position_screen_rows: Vec<Probe>,
    buffer: String,
}

#[derive(Deserialize)]
struct Probe {
    position: usize,
    column: usize,
    posn_col_row: [isize; 2],
}

fn editor(contents: &str) -> Editor {
    let mut buffer = Buffer::new();
    buffer.insert_str(contents);
    Editor::new(buffer).expect("editor")
}

fn recorded_point(snapshot: &Snapshot) -> usize {
    snapshot.buffer.chars().take_while(|character| *character != '▮').filter(|character| *character != '◆').count()
}

#[test]
fn replays_every_recorded_word_wrap_case_through_editor_api() {
    let fixtures: Vec<Fixture> = serde_json::from_str(include_str!("../fixtures/word-wrap.json")).expect("fixture JSON");
    assert_eq!(fixtures.len(), 6, "all committed Emacs recordings are replayed");

    for fixture in &fixtures {
        for snapshot in &fixture.snapshots {
            let mut editor = editor(&snapshot.contents);
            // Recorder width includes the tty continuation-glyph cell; the GUI
            // text body, and therefore this editor's wrap width, has W - 1 cells.
            editor.set_word_wrap_width(snapshot.window_body_width.saturating_sub(1));
            editor.goto_char(recorded_point(snapshot)).expect("recorded point");

            let narrow_divergence = fixture.name == "narrow right window wraps again" && snapshot.label != "wide";
            if !narrow_divergence {
                assert_eq!(editor.visual_cursor_cell().map(|value| value as isize), snapshot.point_posn_col_row, "{}: {} cursor", fixture.name, snapshot.label);
            }
            if narrow_divergence {
                // L19: Emacs truncates sub-50 side-by-side windows despite
                // truncate-lines nil. This editor deliberately wraps instead.
                if snapshot.label == "narrow-right" {
                    assert_eq!(editor.visual_cell_at(17), [0, 1], "{}: {} divergence wraps delta", fixture.name, snapshot.label);
                }
                continue;
            }
            for probe in &snapshot.position_screen_rows {
                // Emacs reports a negative posn column for an off-window position;
                // there is no drawn cell to compare in that case.
                if probe.posn_col_row[0] < 0 { continue; }
                assert_eq!(editor.visual_cell_at(probe.position).map(|value| value as isize), probe.posn_col_row, "{}: {} position {}", fixture.name, snapshot.label, probe.position);
                assert_eq!(editor.logical_column_at(probe.position), probe.column, "{}: {} column {}", fixture.name, snapshot.label, probe.position);
            }
        }
    }
}

#[test]
fn next_previous_are_visual_with_goal_column_and_home_end_stay_logical() {
    let mut editor = editor("zero one two three four five six seven eight nine");
    editor.set_word_wrap_width(21);
    editor.goto_char(0).expect("start");
    editor.handle_key("C-n".parse::<Key>().expect("key"));
    assert_eq!(editor.visual_cursor_cell(), [0, 1]);
    editor.handle_key("C-n".parse::<Key>().expect("key"));
    assert_eq!(editor.visual_cursor_cell(), [0, 2]);
    editor.handle_key("C-p".parse::<Key>().expect("key"));
    assert_eq!(editor.visual_cursor_cell(), [0, 1]);
    editor.handle_key("C-a".parse::<Key>().expect("key"));
    assert_eq!(editor.buffer().point_char_index(), 0, "C-a is logical-line start");
    editor.handle_key("C-e".parse::<Key>().expect("key"));
    assert_eq!(editor.buffer().point_char_index(), editor.buffer().size(), "C-e is logical-line end");
}

#[test]
fn visual_moves_return_to_origin_on_an_unbroken_wrapped_line() {
    let mut editor = editor(&"x".repeat(2_000));
    editor.set_word_wrap_width(24);
    editor.goto_char(0).expect("start");

    for _ in 0..3 { editor.handle_key("C-n".parse::<Key>().expect("key")); }
    for _ in 0..3 { editor.handle_key("C-p".parse::<Key>().expect("key")); }

    assert_eq!(editor.buffer().point_char_index(), 0);
}

#[test]
fn visual_moves_on_a_megabyte_wrapped_line_are_bounded_and_preserve_goal_column() {
    let mut editor = editor(&"x".repeat(1_000_000));
    editor.set_word_wrap_width(24);
    editor.goto_char(0).expect("start");

    let started = Instant::now();
    for _ in 0..20 { editor.handle_key("C-n".parse::<Key>().expect("key")); }
    for _ in 0..20 { editor.handle_key("C-p".parse::<Key>().expect("key")); }
    assert!(started.elapsed() < Duration::from_millis(50), "visual round trip took {:?}", started.elapsed());
    assert_eq!(editor.buffer().point_char_index(), 0);

    editor.goto_char(500_000).expect("deep point");
    editor.handle_key("C-n".parse::<Key>().expect("key"));
    let goal = editor.visual_cursor_cell()[0];
    let started = Instant::now();
    for _ in 0..20 { editor.handle_key("C-n".parse::<Key>().expect("key")); }
    assert!(started.elapsed() < Duration::from_millis(50), "warm visual moves took {:?}", started.elapsed());
    assert_eq!(editor.visual_cursor_cell()[0], goal, "goal column survives row moves");
}

#[test]
fn wrap_layout_suffixes_match_remaining_rows_at_true_row_starts() {
    // A RowIndex slice may only begin at a row boundary emitted by the
    // authoritative layout. Every such suffix must retain the same rows,
    // shifted back into its original scalar coordinate space.
    let mut state = 0x5eed_1234_u64;
    for width in [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 40, 80] {
        for _ in 0..32 {
            let mut line = String::new();
            for _ in 0..96 {
                state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
                match state % 6 {
                    0 => line.push_str("word   "),
                    1 => line.push_str(&"x".repeat(97)),
                    2 => line.push('\t'),
                    3 => line.push_str("超é"),
                    4 => line.push_str("  tail "),
                    _ => line.push_str("abcdef"),
                }
            }
            let layout = omashu_emacs::wrap::WrapLayout::new(&line, width);
            let rows = layout.rows().to_vec();
            for (number, row) in rows.iter().enumerate() {
                let suffix = line.chars().skip(row.start).collect::<String>();
                let scalars = line.chars().collect::<Vec<_>>();
                let continuing = row.start > 0 && row.start < scalars.len()
                    && omashu_emacs::wrap::continues_overlong(scalars[row.start - 1], scalars[row.start]);
                let actual = omashu_emacs::wrap::WrapLayout::continuing(&suffix, width, continuing).rows().iter()
                    .map(|suffix_row| omashu_emacs::wrap::Row {
                        start: suffix_row.start + row.start,
                        end: suffix_row.end + row.start,
                        width: suffix_row.width,
                    }).collect::<Vec<_>>();
                assert_eq!(actual, rows[number..], "width {width}, row {number}, prior {:?}, suffix {:?}", line.chars().skip(row.start.saturating_sub(4)).take(4).collect::<String>(), line.chars().skip(row.start).take(8).collect::<String>());
            }
        }
    }
}

#[test]
fn row_index_matches_wrap_layout_and_invalidates_after_same_length_edit() {
    let mut state = 0x5eed_1234_u64;
    for width in [1, 2, 8, 16, 76, 100] {
        let mut line = "x".repeat(4_200);
        for _ in 0..48 {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            line.push_str(match state % 5 { 0 => "   ", 1 => "\t", 2 => "超", 3 => "é", _ => "word" });
        }
        let mut buffer = Buffer::new();
        buffer.insert_str(&line);
        let expected = omashu_emacs::wrap::WrapLayout::new(&line, width).rows().to_vec();
        let mut index = omashu_emacs::wrap::RowIndex::new();
        for (number, row) in expected.iter().enumerate() {
            assert_eq!(index.row_start(&buffer, 0, width, number), Some(*row), "width {width}, row {number}");
            assert_eq!(index.row_containing(&buffer, 0, width, row.start).map(|(_, found)| found), Some(*row));
        }

        buffer.set_point(0).unwrap();
        buffer.delete_forward();
        buffer.insert_str("y");
        let changed = buffer.line_text(0).unwrap();
        let changed_expected = omashu_emacs::wrap::WrapLayout::new(&changed, width).rows().to_vec();
        assert_eq!(index.row_start(&buffer, 0, width, 1), changed_expected.get(1).copied(), "same-length edit invalidates cached rows");
    }
}

#[test]
fn row_index_does_not_alias_distinct_same_named_buffers() {
    let mut first = Buffer::new();
    first.insert_str("abcdefgh");
    let mut second = Buffer::new();
    second.insert_str("ab cdefg");
    assert_eq!(first.name(), second.name());
    assert_eq!(first.revision(), second.revision());

    let mut index = omashu_emacs::wrap::RowIndex::new();
    assert_eq!(index.row_start(&first, 0, 4, 0), Some(omashu_emacs::wrap::Row { start: 0, end: 4, width: 4 }));
    assert_eq!(index.row_start(&second, 0, 4, 0), Some(omashu_emacs::wrap::Row { start: 0, end: 3, width: 3 }));
}

#[test]
fn row_index_matches_layout_beyond_8192_scalars_with_out_of_order_queries() {
    let mut state = 0x5eed_1234_u64;
    for target in [9_000, 16_384, 40_000, 70_000] {
        let mut line = String::new();
        while line.chars().count() < target {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            match state % 6 {
                0 => line.push_str(&"x".repeat(97)),
                1 => line.push_str("     "),
                2 => line.push('\t'),
                3 => line.push_str("超é"),
                4 => line.push_str(&"overlong".repeat(19)),
                _ => line.push_str("word "),
            }
        }
        for width in [8, 16, 76, 100] {
            let expected = omashu_emacs::wrap::WrapLayout::new(&line, width).rows().to_vec();
            let mut buffer = Buffer::new();
            buffer.insert_str(&line);
            let mut index = omashu_emacs::wrap::RowIndex::new();
            let middle = expected.len() / 2;
            let order = [expected.len() - 1, middle, middle / 2, 0, middle + 1];
            for number in order {
                assert_eq!(index.row_start(&buffer, 0, width, number), Some(expected[number]), "length {target}, width {width}, row {number}");
                assert_eq!(index.row_containing(&buffer, 0, width, expected[number].start), Some((number, expected[number])));
            }
        }
    }
}

#[test]
fn literal_tabs_take_two_cells_and_narrow_split_uses_its_text_width() {
    let mut tabs_editor = editor("ab\tc");
    tabs_editor.set_word_wrap_width(8);
    assert_eq!(tabs_editor.visual_cell_at(2), [2, 0]);
    assert_eq!(tabs_editor.visual_cell_at(3), [4, 0]);
    assert_eq!(tabs_editor.visual_cell_at(4), [5, 0]);

    let mut split = editor("abcdefghijklmnopqrstuv");
    split.set_word_wrap_width(12);
    assert_eq!(split.visual_cell_at(12), [0, 1]);
}

fn assert_incremental_matches_layout(text: &str, width: usize) {
    let expected = omashu_emacs::wrap::WrapLayout::new(text, width).rows().to_vec();
    let actual = omashu_emacs::wrap::IncrementalRows::new(text, width).collect::<Vec<_>>();
    assert_eq!(actual, expected, "width {width}, text {text:?}");
}

#[test]
fn incremental_rows_match_recorded_and_seeded_wrap_inputs() {
    let fixtures: Vec<Fixture> = serde_json::from_str(include_str!("../fixtures/word-wrap.json")).expect("fixture JSON");
    for fixture in &fixtures {
        for snapshot in &fixture.snapshots {
            assert_incremental_matches_layout(&snapshot.contents, snapshot.window_body_width.saturating_sub(1));
        }
    }

    // Deterministic mixed tokens exercise spaces, tabs, overlong words and
    // scalar offsets without depending on an external random generator.
    let mut state = 0x5eed_1234_u64;
    for width in 1..=40 {
        for _ in 0..64 {
            let mut line = String::new();
            for _ in 0..48 {
                state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
                match state % 8 {
                    0 => line.push(' '),
                    1 => line.push_str("   "),
                    2 => line.push('\t'),
                    3 => line.push('超'),
                    4 => line.push('é'),
                    5 => line.push_str("abcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyz"),
                    _ => line.push_str(match state % 3 { 0 => "a", 1 => "word", _ => "xy" }),
                }
            }
            assert_incremental_matches_layout(&line, width);
        }
    }
    for width in 1..=40 { assert_incremental_matches_layout("", width); }
    for width in [8, 16, 76, 100] {
        assert_incremental_matches_layout(&format!("{}{}tail", "x".repeat(9_000), " ".repeat(4_500)), width);
    }
}

#[test]
fn long_attached_space_run_preserves_incremental_parity() {
    let text = format!("{}{}tail", "x".repeat(4_200), " ".repeat(20));
    for width in [8, 16] { assert_incremental_matches_layout(&text, width); }
}

#[test]
fn crlf_whitespace_wraps_without_hanging() {
    use std::{sync::mpsc, thread, time::Duration};

    for text in ["hello\r", "a\rb", "\r\r", "\r", "\r\r\r"] {
        let (done, result) = mpsc::sync_channel(1);
        let text = text.to_owned();
        let worker_text = text.clone();
        let worker = thread::spawn(move || {
            let layout = omashu_emacs::wrap::WrapLayout::new(&worker_text, 2);
            done.send(layout.rows().to_vec()).expect("test receiver remains available");
        });
        let rows = result.recv_timeout(Duration::from_millis(250)).expect("CR whitespace must not leave the layout loop stuck");
        worker.join().expect("layout worker must finish");
        assert!(!rows.is_empty(), "{text:?}");
    }
}

#[test]
fn incremental_long_token_preserves_following_space_breaks() {
    let text = format!("{}   tail words", "x".repeat(4200));
    for width in [8, 16, 76, 100] { assert_incremental_matches_layout(&text, width); }
}

#[test]
fn incremental_rows_match_layout_beyond_the_bounded_window() {
    let boundary = 4096;
    let inputs = [
        "x".repeat(boundary + 128),
        format!("{}     tail words", "x".repeat(boundary + 128)),
        format!("{} boundary", "word ".repeat(boundary / 5)),
        format!("{}\t終é tail", "x".repeat(boundary - 2)),
    ];
    for text in &inputs {
        for width in [8, 16, 76, 100] { assert_incremental_matches_layout(text, width); }
    }
}

#[test]
fn redraw_setter_preserves_known_wrap_source_boundary() {
    let mut windows = omashu_emacs::windows::Windows::new("scratch", 0);
    windows.set_top_screen_row_source(0, 7, 3, 200);
    windows.set_top_screen_row(0, 7, 3);
    let snapshot = windows.snapshots(80, 24).pop().expect("sole window");
    assert_eq!((snapshot.top_line, snapshot.wrap_row, snapshot.wrap_source), (7, 3, 200));
}
