mod support;

use std::{fs, str::FromStr};

use my_emacs::{buffer::Buffer, editor::Editor, keys::Key};
use serde_json::Value;
use support::git_repo::MagitReplayRepo;

#[test]
fn recorded_status_builders_replay_their_setup_commands() {
    let recorded: Vec<Value> = serde_json::from_str(
        &fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/magit-status.json"))
            .expect("read Magit recording"),
    )
    .expect("parse Magit recording");

    assert_eq!(recorded.len(), 12, "all recorded S1 cases are retained");
    for case in recorded {
        let name = case["name"].as_str().expect("case name");
        let snapshot = case["snapshots"].as_array().expect("snapshots").first().expect("initial snapshot");
        let commands = snapshot["setup_commands"].as_array().expect("recorded setup commands");
        let repository = MagitReplayRepo::from_setup_commands(commands).unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(repository.git_output(&["log", "--format=%s"]), snapshot["git_log"].as_str().expect("recorded log"), "{name}");
        let head = repository.git_output(&["rev-parse", "--short", "HEAD"]);
        if let Some(status) = case["snapshots"].as_array().expect("snapshots").iter()
            .find_map(|snapshot| snapshot["contents"].as_str().filter(|contents| contents.contains("Unmerged into")))
        {
            assert!(status.contains(&head), "{name}: recorded status contains replayed HEAD hash");
        }
    }
}

#[test]
fn recorded_status_cases_open_without_later_task_actions() {
    let source = fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/magit-status.cases.el"))
        .expect("read recorded actions");
    let recorded: Vec<Value> = serde_json::from_str(
        &fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/magit-status.json"))
            .expect("read Magit recording"),
    )
    .expect("parse Magit recording");

    let cases = source.split("(:name ").skip(1).map(|case| {
        let name = case.split('"').nth(1).expect("case name");
        let actions = case.split(":actions ").nth(1).expect("case actions").split("))").next().expect("actions end");
        (name, case.contains("magit-record-split-window"), actions)
    }).filter(|(_, _, actions)| {
        // T4 owns all action groups without staging, discard, or commit keys.  The
        // selector is action data, never a recording's human-readable case name.
        // This focused opening replay has no recorded interaction; later T4 action
        // replays add navigation, folding, visit, refresh, and quit snapshots.
        !actions.contains(":keys") && !actions.contains(":command")
    });

    let mut replayed = 0;
    for (name, split, _) in cases {
        let case = recorded.iter().find(|case| case["name"].as_str() == Some(name)).expect("JSON case for recorded action");
        let snapshot = &case["snapshots"][0];
        let repository = MagitReplayRepo::from_setup_commands(snapshot["setup_commands"].as_array().expect("setup commands"))
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        let mut buffer = Buffer::new();
        buffer.set_default_directory(Some(repository.root().to_path_buf()));
        let mut editor = Editor::new(buffer).expect("editor");
        if split {
            editor.select_or_create_buffer(" *magit-left*");
            editor.run_command_by_name("split-window-right").expect("recorded split");
            editor.select_or_create_buffer(" *magit-right*");
            editor.run_command_by_name("other-window").expect("select recorded left window");
        }
        for key in ["C-c", "g"] { editor.handle_key(Key::from_str(key).expect("recorded key")); }
        while editor.git_live_count() > 0 { editor.poll_processes(); std::thread::yield_now(); }
        editor.poll_processes();

        assert_eq!(editor.buffer().contents(), snapshot["contents"].as_str().expect("recorded contents"), "{name}: visible status text");
        replayed += 1;
    }
    assert_eq!(replayed, 1, "action selector identifies the opening-only status recording");
}
