mod support;

use std::{fs, str::FromStr, thread, time::{Duration, Instant}};

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::Key};
use serde_json::Value;
use support::git_repo::MagitReplayRepo;

fn key(editor: &mut Editor, notation: &str) {
    editor.handle_key(Key::from_str(notation).expect("recorded key"));
}

fn wait_for(editor: &mut Editor, name: &str) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        editor.poll_processes();
        if editor.git_live_count() == 0 && editor.buffer().name().starts_with(name) { return; }
        thread::sleep(Duration::from_millis(5));
    }
    panic!("{name} did not finish: {}", editor.echo_message());
}

fn unstaged_snapshot() -> Value {
    serde_json::from_str::<Vec<Value>>(&fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/magit-log.json")).expect("recording"))
        .expect("parse recording").into_iter()
        .find(|case| case["name"] == "diff shows unstaged changes")
        .expect("diff recording")["snapshots"].as_array().expect("snapshots")[0].clone()
}

fn assert_snapshot(editor: &Editor, snapshot: &Value) {
    assert_eq!(editor.buffer().contents(), snapshot["contents"].as_str().expect("contents"));
    let windows = snapshot["windows"].as_array().expect("windows");
    let actual = editor.window_snapshots();
    assert_eq!(actual.len(), windows.len());
    for (actual, expected) in actual.iter().zip(windows) {
        assert_eq!(actual.buffer, expected["buffer"].as_str().expect("buffer"));
        let edges = expected["edges"].as_array().expect("edges");
        assert_eq!(actual.edges, [edges[0].as_u64().unwrap() as usize, edges[1].as_u64().unwrap() as usize, edges[2].as_u64().unwrap() as usize, edges[3].as_u64().unwrap() as usize]);
        assert_eq!(actual.selected, expected["selected"].as_bool().expect("selected"));
        assert_eq!(actual.point, expected["point"].as_u64().expect("point") as usize);
    }
    assert_eq!(editor.buffer().point_char_index(), snapshot["windows"][1]["point"].as_u64().unwrap() as usize - 1);
    assert_eq!(editor.magit_section_at_point(), Some((snapshot["section"]["type"].as_str().unwrap().into(), snapshot["section"]["value"].as_str().unwrap().into())));
    let faces = snapshot["buffer_faces"]["faces"].as_array().expect("faces").iter().map(|face| {
        (face[0].as_u64().unwrap() as usize, face[1].as_u64().unwrap() as usize, face[2].as_str().unwrap().to_owned())
    }).collect::<Vec<_>>();
    assert_eq!(editor.magit_buffer_faces(), faces);
}

#[test]
fn recorded_unstaged_diff_replays_exactly() {
    let snapshot = unstaged_snapshot();
    let repository = MagitReplayRepo::from_setup_commands(snapshot["setup_commands"].as_array().expect("setup")).expect("repository");
    let mut buffer = Buffer::new();
    buffer.set_default_directory(Some(repository.root().to_path_buf()));
    let mut editor = Editor::new(buffer).expect("editor");
    editor.set_process_environment(repository.environment());
    for notation in ["C-c", "g"] { key(&mut editor, notation); }
    wait_for(&mut editor, "magit: ");
    key(&mut editor, "d");
    key(&mut editor, "d");
    wait_for(&mut editor, "magit-diff: ");
    assert_snapshot(&editor, &snapshot);
    key(&mut editor, "q");
    assert_eq!(editor.buffer().name(), format!("magit: {}", repository.root().file_name().unwrap().to_string_lossy()));
}
