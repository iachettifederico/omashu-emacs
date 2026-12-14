mod support;

use std::{fs, str::FromStr, thread, time::{Duration, Instant}};

use my_emacs::{buffer::Buffer, editor::Editor, keys::Key};
use serde_json::Value;
use support::git_repo::MagitReplayRepo;

fn recorded(name: &str) -> Value {
    serde_json::from_str::<Vec<Value>>(
        &fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/magit-branch.json"))
            .expect("read branch recording"),
    )
    .expect("parse branch recording")
    .into_iter()
    .find(|case| case["name"] == name)
    .expect("branch case")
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

fn wait_for_branch_popup(editor: &mut Editor) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while editor.transient_popup().is_none() && Instant::now() < deadline {
        editor.poll_processes();
        thread::sleep(Duration::from_millis(5));
    }
    assert!(editor.transient_popup().is_some(), "branch popup did not finish loading: {}", editor.echo_message());
}

fn assert_snapshot(editor: &Editor, snapshot: &Value) {
    assert_eq!(editor.buffer().contents(), snapshot["buffer"].as_str().expect("visible buffer").replace(['▮', '◆'], ""));
    let expected_windows = snapshot["windows"].as_array().expect("windows");
    let actual_windows = editor.window_snapshots();
    assert_eq!(actual_windows.len(), expected_windows.len());
    for (actual, expected) in actual_windows.iter().zip(expected_windows) {
        assert_eq!(actual.buffer, expected["buffer"].as_str().expect("window buffer"));
        assert_eq!(actual.edges, expected["edges"].as_array().expect("edges").iter().map(|edge| edge.as_u64().expect("edge") as usize).collect::<Vec<_>>()[..]);
        assert_eq!(actual.selected, expected["selected"].as_bool().expect("selected"));
        assert_eq!(actual.point, expected["point"].as_u64().expect("point") as usize);
    }
    assert_eq!(editor.buffer().point_char_index(), expected_windows.iter().find(|window| window["selected"] == true).expect("selected window")["point"].as_u64().expect("point") as usize - 1);
    assert_eq!(editor.magit_section_at_point(), Some((snapshot["section"]["type"].as_str().expect("section type").into(), snapshot["section"]["value"].as_str().expect("section value").into())));
    let expected_faces = snapshot["buffer_faces"]["faces"].as_array().expect("faces").iter().map(|face| {
        (face[0].as_u64().expect("face start") as usize, face[1].as_u64().expect("face end") as usize, face[2].as_str().expect("face name").to_owned())
    }).collect::<Vec<_>>();
    assert_eq!(editor.magit_buffer_faces(), expected_faces);
}

#[test]
fn recorded_checkout_replays_prompt_and_checked_out_status() {
    let case = recorded("checkout feature branch");
    let snapshots = case["snapshots"].as_array().expect("snapshots");
    let snapshot = |label| snapshots.iter().find(|snapshot| snapshot["label"] == label).expect("snapshot label");
    let prompt = snapshot("checkout-prompt");
    let checked_out = snapshot("checked-out");
    let repository = MagitReplayRepo::from_setup_commands(prompt["setup_commands"].as_array().expect("setup commands")).expect("replay repository");
    let mut buffer = Buffer::new();
    buffer.set_default_directory(Some(repository.root().to_path_buf()));
    let mut editor = Editor::new(buffer).expect("editor");
    editor.set_process_environment(repository.environment());

    key(&mut editor, "C-c");
    key(&mut editor, "g");
    wait_for_status(&mut editor);
    key(&mut editor, "b");
    wait_for_branch_popup(&mut editor);
    key(&mut editor, "b");

    let minibuffer = editor.minibuffer().expect("checkout prompt");
    assert_eq!(minibuffer.display_prompt, "Checkout (default feature): ");
    for notation in ["f", "e", "a", "t", "u", "r", "e", "RET"] { key(&mut editor, notation); }
    let expected_messages = case["messages"].as_array().expect("messages").iter().filter_map(Value::as_str).filter(|message| message.starts_with("Running git") || *message == "Git finished").collect::<Vec<_>>();
    assert_eq!(expected_messages, ["Running git checkout feature", "Running git checkout feature", "Git finished"]);
    assert_eq!(editor.echo_message(), expected_messages[0]);
    wait_for_status(&mut editor);

    assert_snapshot(&editor, checked_out);
    assert_eq!(editor.echo_message(), expected_messages[2]);
}

#[test]
fn recorded_create_and_checkout_replays_prompts_and_created_status() {
    let case = recorded("create topic branch");
    let snapshots = case["snapshots"].as_array().expect("snapshots");
    let snapshot = |label| snapshots.iter().find(|snapshot| snapshot["label"] == label).expect("snapshot label");
    let start_prompt = snapshot("start-prompt");
    let name_prompt = snapshot("name-prompt");
    let created = snapshot("created");
    let repository = MagitReplayRepo::from_setup_commands(start_prompt["setup_commands"].as_array().expect("setup commands")).expect("replay repository");
    let mut buffer = Buffer::new();
    buffer.set_default_directory(Some(repository.root().to_path_buf()));
    let mut editor = Editor::new(buffer).expect("editor");
    editor.set_process_environment(repository.environment());

    key(&mut editor, "C-c");
    key(&mut editor, "g");
    wait_for_status(&mut editor);
    key(&mut editor, "b");
    wait_for_branch_popup(&mut editor);
    key(&mut editor, "c");

    assert_eq!(editor.minibuffer().expect("starting-point prompt").display_prompt, start_prompt["display_prompt"].as_str().expect("start prompt"));
    assert_eq!(editor.window_snapshots().iter().map(|window| (window.buffer.as_str(), window.edges, window.selected, window.point)).collect::<Vec<_>>(), vec![("magit: branch-create", [0, 1, 80, 24], false, 25)]);
    key(&mut editor, "RET");
    assert_eq!(editor.minibuffer().expect("branch-name prompt").display_prompt, name_prompt["display_prompt"].as_str().expect("name prompt"));
    for notation in ["t", "o", "p", "i", "c", "RET"] { key(&mut editor, notation); }
    let expected_messages = case["messages"].as_array().expect("messages").iter().filter_map(Value::as_str).filter(|message| message.starts_with("Running git") || *message == "Git finished").collect::<Vec<_>>();
    assert_eq!(expected_messages, ["Running git checkout -b topic main", "Running git checkout -b topic main", "Git finished"]);
    assert_eq!(editor.echo_message(), expected_messages[0]);
    wait_for_status(&mut editor);

    assert_snapshot(&editor, created);
    assert_eq!(editor.echo_message(), expected_messages[2]);
}

#[test]
fn create_and_checkout_empty_or_invalid_name_leaves_the_current_branch_unchanged() {
    let case = recorded("create topic branch");
    let start_prompt = case["snapshots"].as_array().expect("snapshots").iter().find(|snapshot| snapshot["label"] == "start-prompt").expect("start prompt");
    for name in [Vec::new(), vec!["b", "a", "d", "SPC", "n", "a", "m", "e"]] {
        let repository = MagitReplayRepo::from_setup_commands(start_prompt["setup_commands"].as_array().expect("setup commands")).expect("replay repository");
        let mut buffer = Buffer::new();
        buffer.set_default_directory(Some(repository.root().to_path_buf()));
        let mut editor = Editor::new(buffer).expect("editor");
        editor.set_process_environment(repository.environment());

        key(&mut editor, "C-c"); key(&mut editor, "g"); wait_for_status(&mut editor);
        key(&mut editor, "b"); wait_for_branch_popup(&mut editor); key(&mut editor, "c"); key(&mut editor, "RET");
        for notation in name.into_iter().chain(["RET"]) { key(&mut editor, notation); }
        let deadline = Instant::now() + Duration::from_secs(5);
        while editor.git_live_count() > 0 && Instant::now() < deadline { editor.poll_processes(); thread::sleep(Duration::from_millis(5)); }
        assert_eq!(editor.git_live_count(), 0, "invalid branch command did not finish");
        assert!(editor.echo_message().starts_with("Git error:"), "invalid branch name should be rejected by git: {}", editor.echo_message());
        assert!(editor.buffer().contents().starts_with("Head:     main initial"), "failed branch creation must not refresh or change HEAD");
    }
}
