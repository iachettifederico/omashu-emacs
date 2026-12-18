mod support;

use std::{fs, str::FromStr, thread, time::{Duration, Instant}};

use omashu_emacs::{
    buffer::Buffer,
    editor::Editor,
    keys::Key,
    render::{bottom_area_layout, layout_frame_windows},
};
use serde_json::Value;
use support::git_repo::MagitReplayRepo;

fn recording() -> Vec<Value> {
    serde_json::from_str(&fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/buffer-ends.json"))
        .expect("read buffer-end recording"))
        .expect("parse buffer-end recording")
}

fn key(editor: &mut Editor, notation: &str) {
    editor.handle_key(Key::from_str(notation).expect("recorded key"));
}

fn wait_for(editor: &mut Editor, buffer_prefix: &str) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        editor.poll_processes();
        if editor.git_live_count() == 0 && editor.buffer().name().starts_with(buffer_prefix) { return; }
        thread::sleep(Duration::from_millis(5));
    }
    panic!("{buffer_prefix} did not open: {}", editor.echo_message());
}

fn replay_repository(fixture: &str, case: &str) -> MagitReplayRepo {
    let fixture: Vec<Value> = serde_json::from_str(&fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures").join(fixture))
        .expect("read related Magit fixture"))
        .expect("parse related Magit fixture");
    let snapshot = fixture.into_iter().find(|value| value["name"] == case)
        .expect("related recorded case")["snapshots"][0].clone();
    MagitReplayRepo::from_setup_commands(snapshot["setup_commands"].as_array().expect("recorded setup"))
        .expect("replay repository")
}

fn editor_for(repository: &MagitReplayRepo) -> Editor {
    let mut buffer = Buffer::new();
    buffer.set_default_directory(Some(repository.root().to_path_buf()));
    let mut editor = Editor::new(buffer).expect("editor");
    editor.set_process_environment(repository.environment());
    key(&mut editor, "C-c");
    key(&mut editor, "g");
    wait_for(&mut editor, "magit: ");
    editor
}

fn offset(contents: &str, point: &Value) -> usize {
    let line = point["line"].as_u64().expect("point line") as usize;
    let column = point["column"].as_u64().expect("point column") as usize;
    contents.lines().take(line.saturating_sub(1)).map(|line| line.chars().count() + 1).sum::<usize>() + column
}

/// The desktop's public render boundary must use the selected window's saved point.
fn selected_drawn_point(editor: &Editor) -> (usize, usize) {
    let bottom = bottom_area_layout(24, "", None);
    let frame = layout_frame_windows(80, 24, &bottom, editor.render_window_inputs(80, bottom.buffer_rows));
    let window = frame.windows.into_iter().find(|window| window.selected).expect("selected rendered window");
    let (row, column, _) = window.cursor.expect("selected window cursor");
    (row - window.edges[1], column - window.gutter_columns)
}

fn recorded_drawn_point(snapshot: &Value) -> (usize, usize) {
    let marker = snapshot["buffer"].as_str().expect("recorded visible buffer");
    let before_cursor = marker.split_once('▮').expect("visible cursor marker").0;
    let line = before_cursor.chars().filter(|character| *character == '\n').count();
    let column = before_cursor.rsplit('\n').next().expect("cursor line").chars().filter(|character| *character != '◆').count();
    (line, column)
}

fn assert_snapshot(editor: &Editor, snapshot: &Value, name: &str) {
    let contents = editor.buffer().contents();
    let point = offset(&contents, &snapshot["point"]);
    assert_eq!(editor.buffer().point_char_index(), point, "{name}: point at {}", snapshot["label"]);
    assert_eq!(selected_drawn_point(editor), recorded_drawn_point(snapshot), "{name}: selected rendered point at {}", snapshot["label"]);

    let expected_section = snapshot.get("section").and_then(|section| section.get("type")).and_then(Value::as_str)
        .map(|section_type| (section_type.to_owned(), snapshot["section"]["value"].as_str().expect("section value").to_owned()));
    assert_eq!(editor.magit_section_at_point(), expected_section, "{name}: section at {}", snapshot["label"]);

    let expected_mark = snapshot.get("mark").filter(|mark| !mark.is_null());
    match expected_mark {
        Some(mark) => {
            let mark_offset = offset(&contents, mark);
            assert_eq!(editor.buffer().mark_char_index(), Some(mark_offset), "{name}: mark position at {}", snapshot["label"]);
            assert_eq!(editor.buffer().mark(), Some((
                mark["line"].as_u64().unwrap() as usize - 1,
                mark["column"].as_u64().unwrap() as usize,
            )), "{name}: mark line and column at {}", snapshot["label"]);
        }
        None => assert_eq!(editor.buffer().mark_char_index(), None, "{name}: no mark at {}", snapshot["label"]),
    }
    let expected_active = snapshot["region_active"].as_bool().unwrap_or(false);
    assert_eq!(editor.buffer().region_active(), expected_active, "{name}: active region at {}", snapshot["label"]);
    assert_eq!(editor.buffer().active_mark_char_index().is_some(), expected_active, "{name}: active mark at {}", snapshot["label"]);
}

fn assert_mark_echo(editor: &Editor, snapshot: &Value, name: &str) {
    assert_eq!(editor.echo_message(), "Mark set", "{name}: Mark set echo at {}", snapshot["label"]);
}

fn snapshot<'a>(case: &'a Value, label: &str) -> &'a Value {
    case["snapshots"].as_array().expect("snapshots").iter()
        .find(|snapshot| snapshot["label"] == label).unwrap_or_else(|| panic!("snapshot {label}"))
}

fn replay_active_region(editor: &mut Editor, snapshot: &Value, name: &str) {
    key(editor, "C-SPC");
    assert_snapshot(editor, snapshot, name);
    assert_mark_echo(editor, snapshot, name);
}

fn replay_key(editor: &mut Editor, notation: &str, snapshot: &Value, name: &str) {
    key(editor, notation);
    assert_snapshot(editor, snapshot, name);
    assert_mark_echo(editor, snapshot, name);
}

#[test]
fn replays_every_buffer_end_snapshot_through_public_keys() {
    let recorded = recording();
    assert_eq!(recorded.len(), 5, "all buffer-end cases are retained");
    assert_eq!(recorded.iter().map(|case| case["snapshots"].as_array().unwrap().len()).sum::<usize>(), 19, "all buffer-end snapshots, including before state, are retained");

    let plain = recorded.iter().find(|case| case["name"] == "plain buffer C-> then C-<").unwrap();
    let mut plain_editor = Editor::new(Buffer::new()).expect("plain editor");
    plain_editor.insert_current_text("first line\nsecond line\nthird line\nfourth line\n");
    plain_editor.goto_char(26).expect("recorded plain point");
    replay_active_region(&mut plain_editor, snapshot(plain, "before"), "plain");
    replay_key(&mut plain_editor, "C->", snapshot(plain, "C-> end"), "plain");
    replay_key(&mut plain_editor, "C-<", snapshot(plain, "C-< beginning"), "plain");

    let dired = recorded.iter().find(|case| case["name"] == "dired C-> then C-< follows remaps").unwrap();
    let directory = tempfile::tempdir().expect("dired fixture");
    for name in ["alpha-dir", "beta-dir", "empty-dir"] { fs::create_dir(directory.path().join(name)).expect("dired directory"); }
    for name in ["alpha-link", "alpha.txt", "beta.txt", "run.sh"] { fs::write(directory.path().join(name), "fixture\n").expect("dired file"); }
    let mut dired_editor = Editor::new(Buffer::new()).expect("dired editor");
    dired_editor.dired(directory.path());
    replay_active_region(&mut dired_editor, snapshot(dired, "before"), "dired");
    replay_key(&mut dired_editor, "C->", snapshot(dired, "C-> dired bottom"), "dired");
    replay_key(&mut dired_editor, "C-<", snapshot(dired, "C-< dired top"), "dired");

    let status = recorded.iter().find(|case| case["name"] == "magit status C and M buffer ends").unwrap();
    let repository = replay_repository("magit-status.json", "status layout level two");
    let mut status_editor = editor_for(&repository);
    status_editor.goto_magit_section("untracked", "nil").expect("recorded status point");
    replay_active_region(&mut status_editor, snapshot(status, "before"), "status");
    for (key_name, label) in [("C->", "C-> status end"), ("C-<", "C-< status beginning"), ("M->", "M-> status end"), ("M-<", "M-< status beginning")] {
        replay_key(&mut status_editor, key_name, snapshot(status, label), "status");
    }

    let log = recorded.iter().find(|case| case["name"] == "magit log C-> then C-<").unwrap();
    let repository = replay_repository("magit-status.json", "status layout level two");
    let mut log_editor = editor_for(&repository);
    key(&mut log_editor, "l"); key(&mut log_editor, "l"); wait_for(&mut log_editor, "magit-log: ");
    assert_snapshot(&log_editor, snapshot(log, "log opened"), "log");
    assert_snapshot(&log_editor, snapshot(log, "before"), "log");
    replay_key(&mut log_editor, "C->", snapshot(log, "C-> log end"), "log");
    replay_key(&mut log_editor, "C-<", snapshot(log, "C-< log beginning"), "log");

    let diff = recorded.iter().find(|case| case["name"] == "magit diff C-> then C-<").unwrap();
    let repository = replay_repository("magit-status.json", "status layout level two");
    let mut diff_editor = editor_for(&repository);
    diff_editor.goto_magit_section("file", "tracked.txt").expect("recorded diff point");
    key(&mut diff_editor, "d"); key(&mut diff_editor, "d"); wait_for(&mut diff_editor, "magit-diff: ");
    assert_snapshot(&diff_editor, snapshot(diff, "diff opened"), "diff");
    assert_snapshot(&diff_editor, snapshot(diff, "before"), "diff");
    replay_key(&mut diff_editor, "C->", snapshot(diff, "C-> diff end"), "diff");
    replay_key(&mut diff_editor, "C-<", snapshot(diff, "C-< diff beginning"), "diff");
}
