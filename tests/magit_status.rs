mod support;

use std::{fs, str::FromStr};

use my_emacs::{buffer::Buffer, editor::Editor, keys::Key};
use serde_json::Value;
use support::git_repo::MagitReplayRepo;

fn recorded() -> Vec<Value> {
    serde_json::from_str(
        &fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/magit-status.json"))
            .expect("read Magit recording"),
    )
    .expect("parse Magit recording")
}

fn open_status(repository: &MagitReplayRepo) -> Editor {
    let mut buffer = Buffer::new();
    buffer.set_default_directory(Some(repository.root().to_path_buf()));
    let mut editor = Editor::new(buffer).expect("editor");
    for key in ["C-c", "g"] { editor.handle_key(Key::from_str(key).expect("recorded key")); }
    let request_id = editor.magit_status_request_id().expect("status request id");
    // The fixture builder is the Git oracle.  Deliver its completed reads through
    // the public completion boundary, keeping navigation replay deterministic.
    for (key, arguments) in [
        ("status", &["-c", "core.quotepath=false", "status", "--porcelain=v1", "--branch"][..]),
        ("subject", &["log", "-1", "--format=%s"][..]),
        ("upstream-subject", &["log", "-1", "--format=%s", "@{upstream}"][..]),
        ("unstaged-diff", &["diff", "--no-ext-diff", "--unified=3"][..]),
        ("staged-diff", &["diff", "--cached", "--no-ext-diff", "--unified=3"][..]),
        ("stashes", &["stash", "list", "--format=%gd %s"][..]),
        ("unpushed", &["log", "--format=%h %s", "@{upstream}..HEAD"][..]),
    ] {
        editor.deliver_magit_status_result(request_id, key, repository.git_output(arguments));
    }
    editor
}

fn point_offset(contents: &str, line: usize, column: usize) -> usize {
    contents.lines().take(line.saturating_sub(1)).map(|line| line.chars().count() + 1).sum::<usize>() + column
}

fn visible_recording(snapshot: &Value) -> String {
    snapshot["buffer"].as_str().expect("recorded visible buffer").replace(['▮', '◆'], "")
}

fn deliver_status_from_repository(editor: &mut Editor, repository: &MagitReplayRepo, request_id: u64) {
    for (key, arguments) in [
        ("status", &["-c", "core.quotepath=false", "status", "--porcelain=v1", "--branch"][..]),
        ("subject", &["log", "-1", "--format=%s"][..]),
        ("upstream-subject", &["log", "-1", "--format=%s", "@{upstream}"][..]),
        ("unstaged-diff", &["diff", "--no-ext-diff", "--unified=3"][..]),
        ("staged-diff", &["diff", "--cached", "--no-ext-diff", "--unified=3"][..]),
        ("stashes", &["stash", "list", "--format=%gd %s"][..]),
        ("unpushed", &["log", "--format=%h %s", "@{upstream}..HEAD"][..]),
    ] {
        editor.deliver_magit_status_result(request_id, key, repository.git_output(arguments));
    }
}

#[test]
fn recorded_status_builders_replay_their_setup_commands() {
    let recorded = recorded();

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

fn deliver_status(editor: &mut Editor, request_id: u64, subject: &str, file: &str) {
    for (key, output) in [
        ("status", format!("## main\n?? {file}\n")),
        ("subject", format!("{subject}\n")),
        ("upstream-subject", String::new()),
        ("unstaged-diff", String::new()),
        ("staged-diff", String::new()),
        ("stashes", String::new()),
        ("unpushed", String::new()),
    ] {
        editor.deliver_magit_status_result(request_id, key, output);
    }
}

#[test]
fn only_the_newest_in_flight_status_request_renders() {
    let fixture = recorded().into_iter().find(|case| case["name"] == "status layout level two").expect("layout fixture");
    let snapshot = &fixture["snapshots"][0];
    let repository = MagitReplayRepo::from_setup_commands(snapshot["setup_commands"].as_array().expect("setup commands")).expect("replay repository");
    let mut buffer = Buffer::new();
    buffer.set_default_directory(Some(repository.root().to_path_buf()));
    let mut editor = Editor::new(buffer).expect("editor");

    // Start both gathers before polling any Git completion. The test handoff then
    // deliberately delivers the old gather after the new one.
    editor.run_command_by_name("magit-status").expect("first status request");
    let older = editor.magit_status_request_id().expect("first request id");
    editor.run_command_by_name("magit-status").expect("second status request");
    let newer = editor.magit_status_request_id().expect("second request id");
    assert!(newer > older, "two unpolled gathers have distinct request ids");

    deliver_status(&mut editor, newer, "new status", "new.txt");
    deliver_status(&mut editor, older, "old status", "old.txt");

    assert_eq!(editor.buffer().contents(), "Head:     main new status\n\nUntracked files (1)\nnew.txt\n\n");
    assert_eq!(editor.magit_section_at_point(), Some(("untracked".into(), "nil".into())));
}

#[test]
fn recorded_navigation_and_folding_replay_visible_snapshots() {
    let source = fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/magit-status.cases.el"))
        .expect("read recorded actions");
    let recorded = recorded();
    let cases = source.split("(:name ").skip(1).map(|case| {
        let name = case.split('"').nth(1).expect("case name");
        let actions = case.split(":actions ").nth(1).expect("case actions").split("))").next().expect("actions end");
        (name, actions)
    }).filter(|(_, actions)| {
        let keys = actions.split(":keys ").skip(1).filter_map(|action| action.split('"').nth(1));
        let keys = keys.collect::<Vec<_>>();
        !keys.is_empty() && keys.iter().all(|key| matches!(*key, "n" | "p" | "TAB"))
    });

    let mut replayed = Vec::new();
    for (name, actions) in cases {
        let case = recorded.iter().find(|case| case["name"].as_str() == Some(name)).expect("JSON case for recorded action");
        let snapshots = case["snapshots"].as_array().expect("snapshots");
        let repository = MagitReplayRepo::from_setup_commands(snapshots[0]["setup_commands"].as_array().expect("setup commands"))
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        let mut editor = open_status(&repository);

        for action in actions.split("(:").skip(1) {
            let fields = format!("(:{action}");
            // Each action names the snapshot it produced; look it up by label, not by position
            // (recordings differ in whether they start with an opening snapshot).
            let label = fields.split(":snapshot ").nth(1).and_then(|value| value.split('"').nth(1));
            let labelled = label.map(|label| snapshots.iter().find(|snapshot| snapshot["label"].as_str() == Some(label)).unwrap_or_else(|| panic!("{name}: snapshot {label} recorded")));
            if let Some(command) = fields.split(":command ").nth(1).and_then(|value| value.split_whitespace().next()) {
                let Some(target) = labelled else { continue; };
                let section = &target["section"];
                editor.goto_magit_section(section["type"].as_str().expect("section type"), section["value"].as_str().expect("section value"))
                    .unwrap_or_else(|| panic!("{name}: command {command} target is a rendered section"));
                let point = &target["point"];
                let recorded_point = point_offset(&editor.buffer().contents(), point["line"].as_u64().unwrap() as usize, point["column"].as_u64().unwrap() as usize);
                editor.goto_char(recorded_point).expect("recorded command point");
                assert_eq!(editor.magit_section_at_point(), Some((section["type"].as_str().unwrap().into(), section["value"].as_str().unwrap().into())), "{name}: command target section");
            }
            if let Some(keys) = fields.split(":keys ").nth(1).and_then(|value| value.split('"').nth(1)) {
                for key in keys.split_whitespace() {
                    editor.handle_key(Key::from_str(key).expect("recorded key"));
                    assert!(editor.echo_message().is_empty(), "{name}: key {key} was dispatched");
                }
            }
            if let Some(snapshot) = labelled {
                assert_eq!(editor.buffer().contents(), visible_recording(snapshot), "{name}: visible text at {}", snapshot["label"]);
                let point = &snapshot["point"];
                let actual = editor.buffer().point_char_index();
                assert_eq!(actual, point_offset(&editor.buffer().contents(), point["line"].as_u64().unwrap() as usize, point["column"].as_u64().unwrap() as usize), "{name}: point at {}", snapshot["label"]);
                assert_eq!(editor.magit_section_at_point(), Some((snapshot["section"]["type"].as_str().unwrap().into(), snapshot["section"]["value"].as_str().unwrap().into())), "{name}: section at {}", snapshot["label"]);
            }
        }
        replayed.push(name.to_owned());
    }
    assert_eq!(replayed, ["next and previous status sections", "tab folds file and section"], "selected action keys are limited to n, p, TAB");
}

#[test]
fn recorded_visit_refresh_and_quit_actions_replay() {
    let source = fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/magit-status.cases.el"))
        .expect("read recorded actions");
    let recorded = recorded();
    let selected = source.split("(:name ").skip(1).filter_map(|case| {
        let name = case.split('"').nth(1)?;
        let actions = case.split(":actions ").nth(1)?.split("))").next()?;
        let keys = actions.split(":keys ").skip(1).filter_map(|action| action.split('"').nth(1));
        keys.into_iter().any(|keys| keys.split_whitespace().any(|key| matches!(key, "RET" | "g" | "q"))).then_some((name, actions))
    });

    let mut replayed = Vec::new();
    for (name, actions) in selected {
        let case = recorded.iter().find(|case| case["name"].as_str() == Some(name)).expect("JSON case for recorded action");
        let snapshots = case["snapshots"].as_array().expect("snapshots");
        let repository = MagitReplayRepo::from_setup_commands(snapshots[0]["setup_commands"].as_array().expect("setup commands"))
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        let mut buffer = Buffer::new();
        buffer.set_default_directory(Some(repository.root().to_path_buf()));
        let mut editor = Editor::new(buffer).expect("editor");
        if actions.contains(":keys \"q\"") {
            editor.get_or_create_buffer(" *magit-left*");
            editor.select_or_create_buffer(" *magit-left*");
            editor.run_command_by_name("split-window-right").expect("recorded split");
            editor.run_command_by_name("other-window").expect("recorded right window");
            editor.select_or_create_buffer(" *magit-right*");
            editor.run_command_by_name("other-window").expect("recorded left window");
        }
        editor.run_command_by_name("magit-status").expect("open status");
        let request_id = editor.magit_status_request_id().expect("status request");
        deliver_status_from_repository(&mut editor, &repository, request_id);

        if actions.contains("magit-record-goto-file") {
            editor.goto_magit_section("file", "tracked.txt").expect("recorded file target");
        }
        if actions.contains("magit-record-goto-hunk") {
            editor.goto_magit_section("file", "tracked.txt").expect("recorded hunk file target");
            editor.handle_key(Key::from_str("TAB").expect("TAB"));
            let hunk = editor.buffer().contents().find("@@").expect("rendered hunk");
            editor.goto_char(hunk + 3).expect("recorded hunk target");
        }
        if actions.contains("magit-record-external-change") {
            fs::write(repository.root().join("external.txt"), "external\n").expect("recorded external change");
        }
        let keys = actions.split(":keys ").skip(1).filter_map(|action| action.split('"').nth(1));
        for key in keys.flat_map(str::split_whitespace) {
            editor.handle_key(Key::from_str(key).expect("recorded key"));
            if key == "g" {
                let request_id = editor.magit_status_request_id().expect("refresh request");
                deliver_status_from_repository(&mut editor, &repository, request_id);
            }
        }
        let snapshot = snapshots.last().expect("recorded result");
        assert_eq!(editor.buffer().contents(), visible_recording(snapshot), "{name}: visible buffer");
        let expected_windows = snapshot["windows"].as_array();
        if let Some(expected_windows) = expected_windows {
            let actual = editor.window_snapshots();
            assert_eq!(actual.len(), expected_windows.len(), "{name}: window count");
            for (actual, expected) in actual.iter().zip(expected_windows) {
                assert_eq!(actual.buffer, expected["buffer"].as_str().expect("window buffer"), "{name}: window buffer");
                let edges: [usize; 4] = expected["edges"].as_array().expect("window edges").iter()
                    .map(|edge| edge.as_u64().unwrap() as usize).collect::<Vec<_>>().try_into().expect("four window edges");
                assert_eq!(actual.edges, edges, "{name}: window edges");
                assert_eq!(actual.selected, expected["selected"].as_bool().expect("window selected"), "{name}: selected window");
            }
        }
        replayed.push(name);
    }
    assert_eq!(replayed, ["full frame status and quit restores split", "return visits file", "return visits hunk line", "refresh shows external change"]);
}
