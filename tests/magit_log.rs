mod support;

use std::{fs, str::FromStr, thread, time::{Duration, Instant}};

use my_emacs::{buffer::Buffer, editor::Editor, keys::Key};
use serde_json::Value;
use support::git_repo::MagitReplayRepo;

fn recorded_log() -> Value {
    serde_json::from_str::<Vec<Value>>(
        &fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/magit-log.json"))
            .expect("read Magit log recording"),
    )
    .expect("parse Magit log recording")
    .into_iter()
    .find(|case| case["name"] == "log opens revision and returns to status")
    .expect("recorded log case")
}

fn recorded_graph_log() -> Value {
    serde_json::from_str::<Vec<Value>>(
        &fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/magit-log.json"))
            .expect("read Magit log recording"),
    )
    .expect("parse Magit log recording")
    .into_iter()
    .find(|case| case["name"] == "log graph shows every ref")
    .expect("recorded graph log case")
}

fn key(editor: &mut Editor, notation: &str) {
    editor.handle_key(Key::from_str(notation).expect("recorded key"));
}

fn wait_for_status(editor: &mut Editor) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        editor.poll_processes();
        if editor.git_live_count() == 0 && editor.buffer().contents().starts_with("Head:") { return; }
        thread::sleep(Duration::from_millis(5));
    }
    panic!("status did not finish: {}", editor.echo_message());
}

fn wait_for_log(editor: &mut Editor) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        editor.poll_processes();
        if editor.git_live_count() == 0 && editor.buffer().name().starts_with("magit-log: ") { return; }
        thread::sleep(Duration::from_millis(5));
    }
    panic!("log did not finish: {}", editor.echo_message());
}

#[test]
fn recorded_log_snapshot_replays_exactly() {
    let case = recorded_log();
    let snapshot = case["snapshots"].as_array().expect("snapshots").iter()
        .find(|snapshot| snapshot["label"] == "log").expect("log snapshot");
    let repository = MagitReplayRepo::from_setup_commands(snapshot["setup_commands"].as_array().expect("setup"))
        .expect("replay repository");
    let mut buffer = Buffer::new();
    buffer.set_default_directory(Some(repository.root().to_path_buf()));
    let mut editor = Editor::new(buffer).expect("editor");
    editor.set_process_environment(repository.environment());

    for notation in ["C-c", "g"] { key(&mut editor, notation); }
    wait_for_status(&mut editor);
    key(&mut editor, "l");
    key(&mut editor, "l");
    wait_for_log(&mut editor);

    assert_eq!(editor.buffer().name(), format!("magit-log: {}", repository.root().file_name().unwrap().to_string_lossy()));
    assert_eq!(editor.buffer().contents(), snapshot["contents"].as_str().expect("contents"));
    let windows = snapshot["windows"].as_array().expect("windows");
    let actual_windows = editor.window_snapshots();
    assert_eq!(actual_windows.len(), windows.len());
    for (actual, expected) in actual_windows.iter().zip(windows) {
        assert_eq!(actual.buffer, expected["buffer"].as_str().expect("window buffer"));
        let expected_edges = expected["edges"].as_array().expect("edges").iter().map(|edge| edge.as_u64().unwrap() as usize).collect::<Vec<_>>();
        assert_eq!(actual.edges, [expected_edges[0], expected_edges[1], expected_edges[2], expected_edges[3]]);
        assert_eq!(actual.selected, expected["selected"].as_bool().expect("selected"));
        assert_eq!(actual.point, expected["point"].as_u64().expect("point") as usize);
    }
    assert_eq!(editor.buffer().point_char_index(), 0);
    assert_eq!(editor.magit_section_at_point(), Some(("commit".into(), "a1a1aa2".into())));
    let expected_faces: Vec<(usize, usize, String)> = snapshot["buffer_faces"]["faces"].as_array().expect("faces").iter().map(|face| {
        (face[0].as_u64().unwrap() as usize, face[1].as_u64().unwrap() as usize, face[2].as_str().unwrap().to_owned())
    }).collect();
    assert_eq!(editor.magit_buffer_faces(), expected_faces);
}

#[test]
fn recorded_graph_log_snapshot_replays_exactly() {
    let case = recorded_graph_log();
    let snapshot = case["snapshots"].as_array().expect("snapshots").iter()
        .find(|snapshot| snapshot["label"] == "graph-log").expect("graph-log snapshot");
    let repository = MagitReplayRepo::from_setup_commands(snapshot["setup_commands"].as_array().expect("setup"))
        .expect("replay repository");
    let mut buffer = Buffer::new();
    buffer.set_default_directory(Some(repository.root().to_path_buf()));
    let mut editor = Editor::new(buffer).expect("editor");
    editor.set_process_environment(repository.environment());

    for notation in ["C-c", "g"] { key(&mut editor, notation); }
    wait_for_status(&mut editor);
    key(&mut editor, "l");
    key(&mut editor, "l");
    wait_for_log(&mut editor);

    assert_eq!(editor.buffer().name(), format!("magit-log: {}", repository.root().file_name().unwrap().to_string_lossy()));
    assert_eq!(editor.buffer().contents(), snapshot["contents"].as_str().expect("contents"));
    let expected_faces: Vec<(usize, usize, String)> = snapshot["buffer_faces"]["faces"].as_array().expect("faces").iter().map(|face| {
        (face[0].as_u64().unwrap() as usize, face[1].as_u64().unwrap() as usize, face[2].as_str().unwrap().to_owned())
    }).collect();
    assert_eq!(editor.magit_buffer_faces(), expected_faces);
}
