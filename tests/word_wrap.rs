use my_emacs::{buffer::Buffer, editor::Editor, keys::Key};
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
