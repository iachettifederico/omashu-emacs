mod support;
#[path = "support/magit_faces.rs"]
mod magit_faces;

use std::{fs, str::FromStr, thread, time::{Duration, Instant}};
use magit_faces::without_l38_hunk_body_faces;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::Key};
use serde_json::Value;
use support::git_repo::{GitRepo, MagitReplayRepo};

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

fn wait_for_minibuffer(editor: &mut Editor) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while editor.minibuffer().is_none() && Instant::now() < deadline {
        editor.poll_processes();
        thread::sleep(Duration::from_millis(5));
    }
    assert!(editor.minibuffer().is_some(), "Magit completion did not open: {}", editor.echo_message());
}

fn wait_for_stash_completion(editor: &mut Editor) {
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut seen_live_stash_process = false;
    while Instant::now() < deadline {
        editor.poll_processes();
        seen_live_stash_process |= editor.git_live_count() > 0;
        if seen_live_stash_process && editor.git_live_count() == 0
            && (editor.echo_message() == "Git finished" || editor.echo_message().starts_with("Git error:"))
        { return; }
        thread::sleep(Duration::from_millis(5));
    }
    panic!("stash did not finish: {}", editor.echo_message());
}

fn wait_for_status_containing(editor: &mut Editor, text: &str) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        editor.poll_processes();
        if editor.buffer().contents().contains(text) { return; }
        thread::sleep(Duration::from_millis(5));
    }
    panic!("status did not contain {text:?}: {}", editor.buffer().contents());
}

fn assert_windows(editor: &Editor, snapshot: &Value) {
    let expected_windows = snapshot["windows"].as_array().expect("windows");
    let actual_windows = editor.window_snapshots();
    assert_eq!(actual_windows.len(), expected_windows.len());
    for (actual, expected) in actual_windows.iter().zip(expected_windows) {
        assert_eq!(actual.buffer, expected["buffer"].as_str().expect("window buffer"));
        assert_eq!(actual.edges, expected["edges"].as_array().expect("edges").iter().map(|edge| edge.as_u64().expect("edge") as usize).collect::<Vec<_>>()[..]);
        assert_eq!(actual.selected, expected["selected"].as_bool().expect("selected"));
        assert_eq!(actual.point, expected["point"].as_u64().expect("point") as usize);
    }
}

fn assert_snapshot(editor: &Editor, snapshot: &Value) {
    assert_eq!(editor.buffer().contents(), snapshot["buffer"].as_str().expect("visible buffer").replace(['▮', '◆'], ""));
    assert_windows(editor, snapshot);
    let expected_windows = snapshot["windows"].as_array().expect("windows");
    assert_eq!(editor.buffer().point_char_index(), expected_windows.iter().find(|window| window["selected"] == true).expect("selected window")["point"].as_u64().expect("point") as usize - 1);
    assert_eq!(editor.magit_section_at_point(), Some((snapshot["section"]["type"].as_str().expect("section type").into(), snapshot["section"]["value"].as_str().expect("section value").into())));
    let expected_faces = snapshot["buffer_faces"]["faces"].as_array().expect("faces").iter().map(|face| {
        (face[0].as_u64().expect("face start") as usize, face[1].as_u64().expect("face end") as usize, face[2].as_str().expect("face name").to_owned())
    }).collect::<Vec<_>>();
    // L38
    assert_eq!(without_l38_hunk_body_faces(editor.magit_buffer_faces(), snapshot["contents"].as_str().expect("status contents")), expected_faces);
}

fn assert_snapshot_contents(editor: &Editor, snapshot: &Value) {
    let mut snapshot = snapshot.clone();
    snapshot["buffer"] = snapshot["contents"].clone();
    assert_snapshot(editor, &snapshot);
}

/// The spin recordings retain Magit's pre-refresh `unpushed` section identity
/// at point even though the refreshed visible status has a `Recent commits`
/// section.  Replay every observable rendered field without inventing that
/// stale internal identity in the editor's fresh section tree.
fn assert_spin_snapshot(editor: &Editor, snapshot: &Value) {
    assert_eq!(editor.buffer().contents(), snapshot["contents"].as_str().expect("visible contents"));
    assert_windows(editor, snapshot);
    let expected_windows = snapshot["windows"].as_array().expect("windows");
    assert_eq!(editor.buffer().point_char_index(), expected_windows.iter().find(|window| window["selected"] == true).expect("selected window")["point"].as_u64().expect("point") as usize - 1);
    if let Some(faces) = snapshot.get("buffer_faces").and_then(|value| value.get("faces")).and_then(Value::as_array) {
        let expected_faces = faces.iter().map(|face| {
            (face[0].as_u64().expect("face start") as usize, face[1].as_u64().expect("face end") as usize, face[2].as_str().expect("face name").to_owned())
        }).collect::<Vec<_>>();
        // L38
        assert_eq!(without_l38_hunk_body_faces(editor.magit_buffer_faces(), snapshot["contents"].as_str().expect("status contents")), expected_faces);
    }
}

fn assert_plain_prompt(editor: &Editor, snapshot: &Value) {
    let minibuffer = editor.minibuffer().expect("recorded minibuffer");
    assert_eq!(minibuffer.display_prompt, snapshot["prompt"].as_str().expect("plain prompt"));
    assert!(minibuffer.candidates.is_empty());
    assert_eq!(minibuffer.point_column, 0);
    assert_windows(editor, snapshot);
}

fn assert_ivy_prompt(editor: &Editor, snapshot: &Value) {
    let minibuffer = editor.minibuffer().expect("recorded Ivy minibuffer");
    assert_eq!(minibuffer.display_prompt, snapshot["display_prompt"].as_str().expect("Ivy display prompt"));
    assert_eq!(minibuffer.input_start_column, snapshot["point"]["column"].as_u64().expect("minibuffer prompt width") as usize);
    assert_eq!(minibuffer.point_column, 0);
    let expected = snapshot["candidate_lines"].as_array().expect("candidate lines").iter().map(|line| line.as_str().expect("candidate line")).collect::<Vec<_>>();
    assert_eq!(minibuffer.candidates.iter().map(|candidate| candidate.text.as_str()).collect::<Vec<_>>(), expected);
    assert_eq!(minibuffer.candidates.iter().find(|candidate| candidate.selected).map(|candidate| candidate.text.as_str()), snapshot["selected"].as_str());
    assert_eq!(snapshot["ivy_height"].as_u64(), Some(10));
    assert_windows(editor, snapshot);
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
    wait_for_minibuffer(&mut editor);
    assert_ivy_prompt(&editor, prompt);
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
    wait_for_minibuffer(&mut editor);
    assert_ivy_prompt(&editor, start_prompt);
    key(&mut editor, "RET");
    assert_plain_prompt(&editor, name_prompt);
    for notation in ["t", "o", "p", "i", "c", "RET"] { key(&mut editor, notation); }
    let expected_messages = case["messages"].as_array().expect("messages").iter().filter_map(Value::as_str).filter(|message| message.starts_with("Running git") || *message == "Git finished").collect::<Vec<_>>();
    assert_eq!(expected_messages, ["Running git checkout -b topic main", "Running git checkout -b topic main", "Git finished"]);
    assert_eq!(editor.echo_message(), expected_messages[0]);
    wait_for_status(&mut editor);

    assert_snapshot(&editor, created);
    assert_eq!(editor.echo_message(), expected_messages[2]);
}

#[test]
fn recorded_stash_and_pop_replay_prompts_and_statuses() {
    let case = recorded("stash and pop work in progress");
    let snapshots = case["snapshots"].as_array().expect("snapshots");
    let snapshot = |label| snapshots.iter().find(|snapshot| snapshot["label"] == label).expect("snapshot label");
    let stash_prompt = snapshot("stash-prompt");
    let stashed = snapshot("stashed");
    let pop_prompt = snapshot("pop-prompt");
    let popped = snapshot("popped");
    let repository = MagitReplayRepo::from_setup_commands(stash_prompt["setup_commands"].as_array().expect("setup commands")).expect("replay repository");
    let mut buffer = Buffer::new();
    buffer.set_default_directory(Some(repository.root().to_path_buf()));
    let mut editor = Editor::new(buffer).expect("editor");
    editor.set_process_environment(repository.environment());

    key(&mut editor, "C-c"); key(&mut editor, "g"); wait_for_status(&mut editor);
    key(&mut editor, "z"); key(&mut editor, "z");
    assert_plain_prompt(&editor, stash_prompt);
    for notation in ["w", "i", "p", "RET"] { key(&mut editor, notation); }
    assert_eq!(editor.echo_message(), "Running git stash create");
    wait_for_stash_completion(&mut editor);
    wait_for_status_containing(&mut editor, "stash@{0} wip");
    // The recorder's `buffer` omits the folded stash row while `contents`
    // preserves it, like Magit's invisible section text.
    assert_snapshot_contents(&editor, stashed);
    assert_eq!(editor.echo_message(), "Git finished");

    key(&mut editor, "z"); key(&mut editor, "p");
    wait_for_minibuffer(&mut editor);
    assert_ivy_prompt(&editor, pop_prompt);
    key(&mut editor, "RET");
    assert_eq!(editor.echo_message(), "Running git stash pop --index stash@{0}");
    wait_for_status(&mut editor);
    assert_snapshot(&editor, popped);
    assert_eq!(editor.echo_message(), "Git finished");
}

#[test]
fn recorded_spin_branches_replay_prompts_statuses_and_refs() {
    for (case_name, prompt_label, final_label, suffix) in [
        ("spin off unpushed commits", "spin-off-name-prompt", "spun-off", "s"),
        ("spin out unpushed commits", "spin-out-name-prompt", "spun-out", "S"),
        ("spin off with nothing unpushed", "spin-off-clean-name-prompt", "spin-off-clean", "s"),
    ] {
        let case = recorded(case_name);
        let snapshots = case["snapshots"].as_array().expect("snapshots");
        let snapshot = |label| snapshots.iter().find(|snapshot| snapshot["label"] == label).expect("snapshot label");
        let prompt = snapshot(prompt_label);
        let finished = snapshot(final_label);
        let repository = MagitReplayRepo::from_setup_commands(prompt["setup_commands"].as_array().expect("setup commands")).expect("replay repository");
        let mut buffer = Buffer::new();
        buffer.set_default_directory(Some(repository.root().to_path_buf()));
        let mut editor = Editor::new(buffer).expect("editor");
        editor.set_process_environment(repository.environment());

        key(&mut editor, "C-c"); key(&mut editor, "g"); wait_for_status(&mut editor);
        key(&mut editor, "b"); wait_for_branch_popup(&mut editor); key(&mut editor, suffix);
        assert_plain_prompt(&editor, prompt);
        for notation in ["s", "p", "u", "n", "RET"] { key(&mut editor, notation); }
        let deadline = Instant::now() + Duration::from_secs(5);
        while editor.git_live_count() > 0 && Instant::now() < deadline { editor.poll_processes(); thread::sleep(Duration::from_millis(5)); }
        assert_eq!(editor.git_live_count(), 0, "spin command did not finish: {}", editor.echo_message());
        assert_spin_snapshot(&editor, finished);
        assert_eq!(editor.echo_message(), "Git finished");

        let decorated = repository.git_output(&["log", "--all", "--decorate=short", "--format=%D %s"]);
        assert!(decorated.contains("spun"), "spin branch must retain the moved commits: {decorated}");
        match suffix {
            "s" if case_name == "spin off unpushed commits" => {
                assert_eq!(repository.git_output(&["branch", "--show-current"]), "spun");
                assert_eq!(repository.git_output(&["rev-parse", "main"]), repository.git_output(&["rev-parse", "origin/main"]));
            }
            "S" => {
                assert_eq!(repository.git_output(&["branch", "--show-current"]), "main");
                assert_ne!(repository.git_output(&["rev-parse", "spun"]), repository.git_output(&["rev-parse", "main"]));
            }
            _ => assert_eq!(repository.git_output(&["branch", "--show-current"]), "spun"),
        }
    }
}

#[cfg(unix)]
#[test]
fn spin_off_keeps_commits_reachable_when_moving_the_old_ref_fails() {
    let repository = GitRepo::new();
    fs::write(repository.root().join("tracked.txt"), "base\n").expect("write base");
    repository.git(&["add", "tracked.txt"]); repository.git(&["commit", "-m", "initial"]);
    let remote = repository.root().parent().expect("repository parent").join("origin.git");
    repository.git(&["init", "--bare", remote.to_str().expect("UTF-8 remote")]);
    repository.git(&["remote", "add", "origin", remote.to_str().expect("UTF-8 remote")]);
    repository.git(&["push", "-u", "origin", "main"]);
    fs::write(repository.root().join("tracked.txt"), "one\n").expect("write first commit");
    repository.git(&["add", "tracked.txt"]); repository.git(&["commit", "-m", "first"]);
    fs::write(repository.root().join("tracked.txt"), "two\n").expect("write second commit");
    repository.git(&["add", "tracked.txt"]); repository.git(&["commit", "-m", "second"]);
    let expected_tip = repository.git_output(&["rev-parse", "HEAD"]);
    fs::write(repository.root().join("later.txt"), "stage after failed move\n").expect("write later file");
    let hook = repository.root().join(".git/hooks/reference-transaction");
    fs::write(&hook, r#"#!/bin/sh
if [ "$1" = prepared ]; then
  while read old new reference; do
    if [ "$reference" = refs/heads/main ]; then exit 1; fi
  done
fi
"#).expect("write reference transaction hook");
    let mut permissions = fs::metadata(&hook).expect("hook metadata").permissions();
    permissions.set_mode(0o755); fs::set_permissions(&hook, permissions).expect("make hook executable");

    let mut buffer = Buffer::new(); buffer.set_default_directory(Some(repository.root().to_path_buf()));
    let mut editor = Editor::new(buffer).expect("editor"); editor.set_process_environment(repository.environment());
    key(&mut editor, "C-c"); key(&mut editor, "g"); wait_for_status(&mut editor);
    key(&mut editor, "b"); wait_for_branch_popup(&mut editor); key(&mut editor, "s");
    for notation in ["s", "p", "u", "n", "RET"] { key(&mut editor, notation); }
    let deadline = Instant::now() + Duration::from_secs(5);
    while editor.git_live_count() > 0 && Instant::now() < deadline { editor.poll_processes(); thread::sleep(Duration::from_millis(5)); }
    assert_eq!(editor.git_live_count(), 0, "failed source move did not finish");
    assert!(editor.echo_message().starts_with("Git error:"), "failed update-ref must be reported: {}", editor.echo_message());
    assert_eq!(repository.git_output(&["rev-parse", "spun"]), expected_tip, "the new branch keeps commits before the old ref moves");
    editor.goto_magit_section("file", "later.txt").expect("later file section");
    key(&mut editor, "s");
    let deadline = Instant::now() + Duration::from_secs(5);
    while repository.git_output(&["diff", "--cached", "--name-only"]) != "later.txt\n" && Instant::now() < deadline { editor.poll_processes(); thread::sleep(Duration::from_millis(5)); }
    assert_eq!(repository.git_output(&["diff", "--cached", "--name-only"]), "later.txt\n", "failed source move must release the workflow lock");
}

#[test]
fn spin_out_with_tracked_changes_switches_to_spin_off_without_losing_them() {
    let repository = GitRepo::new();
    fs::write(repository.root().join("tracked.txt"), "base\n").expect("write base");
    repository.git(&["add", "tracked.txt"]); repository.git(&["commit", "-m", "initial"]);
    let remote = repository.root().parent().expect("repository parent").join("origin.git");
    repository.git(&["init", "--bare", remote.to_str().expect("UTF-8 remote")]);
    repository.git(&["remote", "add", "origin", remote.to_str().expect("UTF-8 remote")]);
    repository.git(&["push", "-u", "origin", "main"]);
    fs::write(repository.root().join("committed.txt"), "unpushed\n").expect("write unpushed commit");
    repository.git(&["add", "committed.txt"]); repository.git(&["commit", "-m", "unpushed"]);
    fs::write(repository.root().join("tracked.txt"), "staged\n").expect("write staged change");
    repository.git(&["add", "tracked.txt"]);
    fs::write(repository.root().join("tracked.txt"), "unstaged\n").expect("write unstaged change");
    let unstaged = repository.git_output(&["diff"]);
    let staged = repository.git_output(&["diff", "--cached"]);

    let mut buffer = Buffer::new(); buffer.set_default_directory(Some(repository.root().to_path_buf()));
    let mut editor = Editor::new(buffer).expect("editor"); editor.set_process_environment(repository.environment());
    key(&mut editor, "C-c"); key(&mut editor, "g"); wait_for_status(&mut editor);
    key(&mut editor, "b"); wait_for_branch_popup(&mut editor); key(&mut editor, "S");
    for notation in ["s", "p", "u", "n", "RET"] { key(&mut editor, notation); }
    let deadline = Instant::now() + Duration::from_secs(5);
    while editor.git_live_count() > 0 && Instant::now() < deadline { editor.poll_processes(); thread::sleep(Duration::from_millis(5)); }
    assert_eq!(repository.git_output(&["diff"]), unstaged, "unstaged tracked changes must survive");
    assert_eq!(repository.git_output(&["diff", "--cached"]), staged, "staged tracked changes must survive");
    assert_eq!(repository.git_output(&["branch", "--show-current"]).trim_end(), "spun");
    assert_eq!(repository.git_output(&["rev-parse", "main"]), repository.git_output(&["rev-parse", "origin/main"]));
    assert_eq!(editor.echo_message(), "Staying on HEAD due to uncommitted changes");
}

#[test]
fn spin_without_upstream_creates_the_branch_without_moving_the_old_one() {
    let repository = GitRepo::new();
    fs::write(repository.root().join("tracked.txt"), "base\n").expect("write base");
    repository.git(&["add", "tracked.txt"]); repository.git(&["commit", "-m", "initial"]);
    fs::write(repository.root().join("tracked.txt"), "local\n").expect("write local commit");
    repository.git(&["add", "tracked.txt"]); repository.git(&["commit", "-m", "local"]);
    let tip = repository.git_output(&["rev-parse", "HEAD"]);
    let mut buffer = Buffer::new(); buffer.set_default_directory(Some(repository.root().to_path_buf()));
    let mut editor = Editor::new(buffer).expect("editor"); editor.set_process_environment(repository.environment());
    key(&mut editor, "C-c"); key(&mut editor, "g"); wait_for_status(&mut editor);
    key(&mut editor, "b"); wait_for_branch_popup(&mut editor); key(&mut editor, "s");
    for notation in ["s", "p", "u", "n", "RET"] { key(&mut editor, notation); }
    let deadline = Instant::now() + Duration::from_secs(5);
    while editor.git_live_count() > 0 && Instant::now() < deadline { editor.poll_processes(); thread::sleep(Duration::from_millis(5)); }
    assert_eq!(repository.git_output(&["rev-parse", "spun"]), tip);
    assert_eq!(repository.git_output(&["rev-parse", "main"]), tip, "no upstream leaves the source branch unchanged");
}

#[test]
fn detached_head_spin_creates_or_checks_out_without_a_source_ref() {
    for suffix in ["s", "S"] {
        let repository = GitRepo::new();
        fs::write(repository.root().join("tracked.txt"), "base\n").expect("write base");
        repository.git(&["add", "tracked.txt"]); repository.git(&["commit", "-m", "initial"]);
        repository.git(&["checkout", "--detach"]);
        let detached = repository.git_output(&["rev-parse", "HEAD"]);
        let mut buffer = Buffer::new(); buffer.set_default_directory(Some(repository.root().to_path_buf()));
        let mut editor = Editor::new(buffer).expect("editor"); editor.set_process_environment(repository.environment());
        key(&mut editor, "C-c"); key(&mut editor, "g"); wait_for_status(&mut editor);
        key(&mut editor, "b"); wait_for_branch_popup(&mut editor); key(&mut editor, suffix);
        for notation in ["s", "p", "u", "n", "RET"] { key(&mut editor, notation); }
        let deadline = Instant::now() + Duration::from_secs(5);
        while editor.git_live_count() > 0 && Instant::now() < deadline { editor.poll_processes(); thread::sleep(Duration::from_millis(5)); }
        assert_eq!(repository.git_output(&["rev-parse", "spun"]), detached);
        assert_eq!(repository.git_output(&["branch", "--show-current"]).trim_end(), if suffix == "s" { "spun" } else { "" });
    }
}

#[test]
fn spin_off_existing_name_uses_magits_error_message() {
    let repository = GitRepo::new();
    fs::write(repository.root().join("tracked.txt"), "base\n").expect("write base");
    repository.git(&["add", "tracked.txt"]); repository.git(&["commit", "-m", "initial"]);
    repository.git(&["branch", "spun"]);
    let mut buffer = Buffer::new(); buffer.set_default_directory(Some(repository.root().to_path_buf()));
    let mut editor = Editor::new(buffer).expect("editor"); editor.set_process_environment(repository.environment());
    key(&mut editor, "C-c"); key(&mut editor, "g"); wait_for_status(&mut editor);
    key(&mut editor, "b"); wait_for_branch_popup(&mut editor); key(&mut editor, "s");
    for notation in ["s", "p", "u", "n", "RET"] { key(&mut editor, notation); }
    let deadline = Instant::now() + Duration::from_secs(5);
    while editor.git_live_count() > 0 && Instant::now() < deadline { editor.poll_processes(); thread::sleep(Duration::from_millis(5)); }
    assert_eq!(editor.echo_message(), "Cannot spin off spun.  It already exists");
    assert_eq!(repository.git_output(&["branch", "--show-current"]).trim_end(), "main");
}

#[test]
fn stash_subjects_preserve_magit_and_plain_git_messages_across_refreshes() {
    let repository = GitRepo::new();
    fs::write(repository.root().join("tracked.txt"), "base\n").expect("write base");
    repository.git(&["add", "tracked.txt"]);
    repository.git(&["commit", "-m", "initial"]);
    fs::write(repository.root().join("tracked.txt"), "wip change\n").expect("write wip change");
    let mut buffer = Buffer::new();
    buffer.set_default_directory(Some(repository.root().to_path_buf()));
    let mut editor = Editor::new(buffer).expect("editor");
    editor.set_process_environment(repository.environment());

    key(&mut editor, "C-c"); key(&mut editor, "g"); wait_for_status(&mut editor);
    key(&mut editor, "z"); key(&mut editor, "z");
    for notation in ["w", "i", "p", "RET"] { key(&mut editor, notation); }
    wait_for_stash_completion(&mut editor);
    wait_for_status_containing(&mut editor, "stash@{0} wip");
    assert_eq!(repository.git_output(&["stash", "list", "--format=%gs"]).trim_end(), "wip");
    key(&mut editor, "g"); wait_for_status(&mut editor);
    assert!(editor.buffer().contents().contains("stash@{0} wip\n"));

    repository.git(&["stash", "clear"]);
    fs::write(repository.root().join("tracked.txt"), "outside change\n").expect("write outside change");
    repository.git(&["stash", "push", "-m", "outside"]);
    key(&mut editor, "g"); wait_for_status(&mut editor);
    assert!(editor.buffer().contents().contains("stash@{0} On main: outside\n"));
}

#[cfg(unix)]
#[test]
fn stash_store_failure_leaves_create_route_changes_in_place() {
    let repository = GitRepo::new();
    fs::write(repository.root().join("tracked.txt"), "base\n").expect("write base");
    repository.git(&["add", "tracked.txt"]);
    repository.git(&["commit", "-m", "initial"]);
    fs::write(repository.root().join("tracked.txt"), "wip change\n").expect("write wip change");
    fs::write(repository.root().join("later.txt"), "stage after failed store\n").expect("write later file");
    let hooks = repository.root().join(".git/hooks");
    let hook = hooks.join("reference-transaction");
    fs::write(&hook, r#"#!/bin/sh
if [ "$1" = prepared ]; then
  while read old new reference; do
    if [ "$reference" = refs/stash ]; then exit 1; fi
  done
fi
"#).expect("write reference transaction hook");
    let mut permissions = fs::metadata(&hook).expect("hook metadata").permissions();
    permissions.set_mode(0o755);
    fs::set_permissions(&hook, permissions).expect("make hook executable");

    let mut buffer = Buffer::new();
    buffer.set_default_directory(Some(repository.root().to_path_buf()));
    let mut editor = Editor::new(buffer).expect("editor");
    editor.set_process_environment(repository.environment());
    key(&mut editor, "C-c"); key(&mut editor, "g"); wait_for_status(&mut editor);
    key(&mut editor, "z"); key(&mut editor, "z");
    for notation in ["w", "i", "p", "RET"] { key(&mut editor, notation); }
    wait_for_stash_completion(&mut editor);
    assert!(editor.echo_message().starts_with("Git error:"), "failed stash store must be reported: {}", editor.echo_message());
    assert_eq!(repository.git_output(&["stash", "list", "--format=%gs"]), "", "failed create-route store must not create a stash entry");
    assert_eq!(fs::read_to_string(repository.root().join("tracked.txt")).expect("read working tree"), "wip change\n", "failed create-route store must leave worktree changes in place");
    editor.goto_magit_section("file", "later.txt").expect("later file section");
    key(&mut editor, "s");
    let deadline = Instant::now() + Duration::from_secs(5);
    while repository.git_output(&["diff", "--cached", "--name-only"]) != "later.txt\n" && Instant::now() < deadline { editor.poll_processes(); thread::sleep(Duration::from_millis(5)); }
    assert_eq!(repository.git_output(&["diff", "--cached", "--name-only"]), "later.txt\n", "failed stash store must release the workflow lock");
}

#[test]
fn stash_pop_conflict_is_reported_in_the_echo_area() {
    let repository = GitRepo::new();
    fs::write(repository.root().join("tracked.txt"), "base\n").expect("write base");
    repository.git(&["add", "tracked.txt"]);
    repository.git(&["commit", "-m", "initial"]);
    fs::write(repository.root().join("tracked.txt"), "stashed change\n").expect("write stash change");
    fs::write(repository.root().join("untracked.txt"), "untracked stash change\n").expect("write untracked change");
    let mut buffer = Buffer::new();
    buffer.set_default_directory(Some(repository.root().to_path_buf()));
    let mut editor = Editor::new(buffer).expect("editor");
    editor.set_process_environment(repository.environment());

    key(&mut editor, "C-c"); key(&mut editor, "g"); wait_for_status(&mut editor);
    key(&mut editor, "z"); key(&mut editor, "-"); key(&mut editor, "u"); key(&mut editor, "z"); key(&mut editor, "RET");
    wait_for_stash_completion(&mut editor);
    wait_for_status_containing(&mut editor, "stash@{0}");
    assert_eq!(repository.git_output(&["status", "--porcelain"]), "", "empty answer uses the stash default and --include-untracked stashes every change");
    fs::write(repository.root().join("tracked.txt"), "conflicting change\n").expect("write conflict");
    key(&mut editor, "z"); key(&mut editor, "p"); wait_for_minibuffer(&mut editor); key(&mut editor, "RET");
    let deadline = Instant::now() + Duration::from_secs(5);
    while editor.git_live_count() > 0 && Instant::now() < deadline { editor.poll_processes(); thread::sleep(Duration::from_millis(5)); }
    assert_eq!(editor.git_live_count(), 0, "stash pop did not finish");
    assert!(editor.echo_message().starts_with("Git error:"), "stash conflict must be reported: {}", editor.echo_message());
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
        key(&mut editor, "b"); wait_for_branch_popup(&mut editor); key(&mut editor, "c"); wait_for_minibuffer(&mut editor); key(&mut editor, "RET");
        for notation in name.into_iter().chain(["RET"]) { key(&mut editor, notation); }
        let deadline = Instant::now() + Duration::from_secs(5);
        while editor.git_live_count() > 0 && Instant::now() < deadline { editor.poll_processes(); thread::sleep(Duration::from_millis(5)); }
        assert_eq!(editor.git_live_count(), 0, "invalid branch command did not finish");
        assert!(editor.echo_message().starts_with("Git error:"), "invalid branch name should be rejected by git: {}", editor.echo_message());
        assert!(editor.buffer().contents().starts_with("Head:     main initial"), "failed branch creation must not refresh or change HEAD");
    }
}
