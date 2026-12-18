mod support;
#[path = "support/magit_faces.rs"]
mod magit_faces;

use std::{fs, process::Command, str::FromStr, thread, time::{Duration, Instant}};
use magit_faces::without_l38_hunk_body_faces;

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::Key};
use serde_json::Value;
use support::git_repo::{GitRepo, MagitReplayRepo};

fn recorded(name: &str) -> Value {
    serde_json::from_str::<Vec<Value>>(
        &fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/magit-rebase.json"))
            .expect("read rebase recording"),
    )
    .expect("parse rebase recording")
    .into_iter()
    .find(|case| case["name"] == name)
    .expect("rebase case")
}

fn key(editor: &mut Editor, notation: &str) { editor.handle_key(Key::from_str(notation).expect("recorded key")); }

fn wait_for(editor: &mut Editor, condition: impl Fn(&Editor) -> bool, description: &str) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        editor.poll_processes();
        if condition(editor) { return; }
        thread::sleep(Duration::from_millis(5));
    }
    panic!("{description}: {}", editor.echo_message());
}

fn wait_for_status(editor: &mut Editor) {
    wait_for(editor, |editor| editor.git_live_count() == 0 && editor.buffer().contents().starts_with("Head:"), "status did not finish");
}

fn assert_windows(editor: &Editor, snapshot: &Value) {
    let expected = snapshot["windows"].as_array().expect("windows");
    let actual = editor.window_snapshots();
    assert_eq!(actual.len(), expected.len());
    for (actual, expected) in actual.iter().zip(expected) {
        assert_eq!(actual.buffer, expected["buffer"].as_str().expect("window buffer"));
        assert_eq!(actual.edges, expected["edges"].as_array().expect("edges").iter().map(|edge| edge.as_u64().expect("edge") as usize).collect::<Vec<_>>()[..]);
        assert_eq!(actual.selected, expected["selected"].as_bool().expect("selected"));
        assert_eq!(actual.point, expected["point"].as_u64().expect("point") as usize);
    }
}

fn editor_for(repository: &GitRepo) -> Editor {
    let mut buffer = Buffer::new(); buffer.set_default_directory(Some(repository.root().to_path_buf()));
    let mut editor = Editor::new(buffer).expect("editor"); editor.set_process_environment(repository.environment());
    key(&mut editor, "C-c"); key(&mut editor, "g"); wait_for_status(&mut editor); editor
}

fn assert_snapshot(editor: &Editor, snapshot: &Value) {
    assert_eq!(editor.buffer().contents(), snapshot["contents"].as_str().expect("contents"));
    assert_windows(editor, snapshot);
    let selected = snapshot["windows"].as_array().expect("windows").iter().find(|window| window["selected"] == true).expect("selected window");
    assert_eq!(editor.buffer().point_char_index(), selected["point"].as_u64().expect("point") as usize - 1);
    let expected_faces = snapshot["buffer_faces"]["faces"].as_array().expect("faces").iter().map(|face| {
        (face[0].as_u64().expect("face start") as usize, face[1].as_u64().expect("face end") as usize, face[2].as_str().expect("face").to_owned())
    }).collect::<Vec<_>>();
    let actual_faces = editor.magit_buffer_faces();
    let actual_faces = if editor.buffer().name().starts_with("magit: ") {
        // L38
        without_l38_hunk_body_faces(actual_faces, snapshot["contents"].as_str().expect("status contents"))
    } else { actual_faces };
    assert_eq!(actual_faces, expected_faces);
}

fn assert_contents_windows_point(editor: &Editor, snapshot: &Value, description: &str) {
    assert_eq!(editor.buffer().contents(), snapshot["contents"].as_str().expect(description));
    assert_windows(editor, snapshot);
    let selected = snapshot["windows"].as_array().expect("windows").iter().find(|window| window["selected"] == true).expect("selected window");
    assert_eq!(editor.buffer().point_char_index(), selected["point"].as_u64().expect("point") as usize - 1);
}

fn assert_todo_snapshot(editor: &Editor, snapshot: &Value) {
    assert_contents_windows_point(editor, snapshot, "todo contents");
    let commands = editor.buffer().contents().find("# Commands:").expect("Commands heading");
    let expected = snapshot["buffer_faces"]["faces"].as_array().expect("faces").iter().map(|face| {
        (face[0].as_u64().expect("face start") as usize, face[1].as_u64().expect("face end") as usize, face[2].as_str().expect("face").to_owned())
    }).collect::<Vec<_>>();
    let actual = editor.magit_buffer_faces();

    // Preserve the exact run-level assertion for the part L34 already covered.
    assert_eq!(actual.iter().filter(|(_, end, _)| *end <= commands).cloned().collect::<Vec<_>>(), expected.iter().filter(|(_, end, _)| *end <= commands).cloned().collect::<Vec<_>>());

    let face_at = |faces: &[(usize, usize, String)], offset| faces.iter()
        .find(|(start, end, _)| *start <= offset && offset < *end)
        .map(|(_, _, face)| face.clone()).unwrap_or_else(|| "default".to_owned());
    let mut differences = Vec::new();
    for (offset, character) in editor.buffer().contents().chars().enumerate() {
        if character == '\n' { continue; }
        let recorded = face_at(&expected, offset);
        let rendered = face_at(&actual, offset);
        if recorded != rendered {
            let prefix = editor.buffer().contents().chars().take(offset).collect::<String>();
            differences.push(format!("{}:{} {:?}: recording={recorded}, render={rendered}", prefix.matches('\n').count() + 1, prefix.rsplit('\n').next().expect("line prefix").chars().count() + 1, character));
        }
    }
    assert!(differences.is_empty(), "todo drawn-character face differences:\n{}", differences.join("\n"));
}

#[test]
fn status_reads_configured_push_branch_and_decorates_every_unpushed_ref() {
    let repository = GitRepo::new();
    fs::write(repository.root().join("tracked.txt"), "base\n").expect("write base");
    repository.git(&["add", "tracked.txt"]); repository.git(&["commit", "-m", "initial"]);
    repository.git(&["init", "--bare", "../origin.git"]);
    repository.git(&["remote", "add", "origin", "../origin.git"]);
    repository.git(&["push", "-u", "origin", "main"]);
    fs::write(repository.root().join("one.txt"), "one\n").expect("write one");
    repository.git(&["add", "one.txt"]); repository.git(&["commit", "-m", "one"]);
    repository.git(&["branch", "side"]);
    fs::write(repository.root().join("two.txt"), "two\n").expect("write two");
    repository.git(&["add", "two.txt"]); repository.git(&["commit", "-m", "two"]);
    repository.git(&["config", "remote.pushDefault", "origin"]);
    let editor = editor_for(&repository);
    assert!(editor.buffer().contents().contains("Push:     origin/main initial\n"), "configured push branch must show its own subject: {}", editor.buffer().contents());
    assert!(editor.buffer().contents().contains("side one\n"), "an older unpushed commit retains its local decoration: {}", editor.buffer().contents());
    assert!(editor.magit_buffer_faces().iter().any(|(_, _, face)| face == "magit-branch-local"), "side must receive the local-branch face");

    repository.git(&["config", "--unset", "remote.pushDefault"]);
    let editor = editor_for(&repository);
    assert!(!editor.buffer().contents().contains("Push:"), "an unconfigured push branch omits its header: {}", editor.buffer().contents());
}

#[test]
fn recorded_noninteractive_rebases_replay_popup_ivy_status_and_refs() {
    let popup_case = serde_json::from_str::<Vec<Value>>(
        &fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/magit-transient.json")).expect("read transient recording"),
    ).expect("parse transient recording").into_iter().find(|case| case["name"] == "rebase transient closes with C-g").expect("rebase popup case");
    let popup = popup_case["snapshots"].as_array().expect("snapshots").iter().find(|snapshot| snapshot["label"] == "popup").expect("popup");
    let closed = popup_case["snapshots"].as_array().expect("snapshots").iter().find(|snapshot| snapshot["label"] == "closed").expect("closed");
    let popup_repository = MagitReplayRepo::from_setup_commands(popup["setup_commands"].as_array().expect("setup")).expect("popup repository");
    let mut popup_buffer = Buffer::new(); popup_buffer.set_default_directory(Some(popup_repository.root().to_path_buf()));
    let mut popup_editor = Editor::new(popup_buffer).expect("editor"); popup_editor.set_process_environment(popup_repository.environment());
    key(&mut popup_editor, "C-c"); key(&mut popup_editor, "g"); wait_for_status(&mut popup_editor); key(&mut popup_editor, "r");
    wait_for(&mut popup_editor, |editor| editor.transient_popup().is_some(), "rebase popup did not open");
    let (text, faces) = popup_editor.transient_popup().expect("popup");
    assert_eq!(text, popup["transient"]["text"].as_str().expect("popup text"));
    assert_eq!(faces.into_iter().map(|face| (face.start, face.end, face.face.to_owned())).collect::<Vec<_>>(), popup["transient"]["faces"].as_array().expect("faces").iter().map(|face| (face[0].as_u64().unwrap() as usize, face[1].as_u64().unwrap() as usize, face[2].as_str().unwrap().to_owned())).collect::<Vec<_>>());
    assert_windows(&popup_editor, popup); key(&mut popup_editor, "C-g"); assert_windows(&popup_editor, closed);

    for (name, suffix, prompt_label, final_label) in [
        ("rebase onto upstream", "u", None, "rebased-onto-upstream"),
        ("rebase onto push remote", "p", None, "rebased-onto-push-remote"),
        ("rebase onto selected branch", "e", Some("rebase-onto-prompt"), "rebased-onto-selected-branch"),
    ] {
        let case = recorded(name);
        let snapshots = case["snapshots"].as_array().expect("snapshots");
        let final_snapshot = snapshots.iter().find(|snapshot| snapshot["label"] == final_label).expect("final snapshot");
        let repository = MagitReplayRepo::from_setup_commands(final_snapshot["setup_commands"].as_array().expect("setup")).expect("replay repository");
        let mut buffer = Buffer::new(); buffer.set_default_directory(Some(repository.root().to_path_buf()));
        let mut editor = Editor::new(buffer).expect("editor"); editor.set_process_environment(repository.environment());
        key(&mut editor, "C-c"); key(&mut editor, "g"); wait_for_status(&mut editor); key(&mut editor, "r");
        wait_for(&mut editor, |editor| editor.transient_popup().is_some(), "rebase popup did not open"); key(&mut editor, suffix);
        if let Some(prompt_label) = prompt_label {
            let prompt = snapshots.iter().find(|snapshot| snapshot["label"] == prompt_label).expect("prompt snapshot");
            wait_for(&mut editor, |editor| editor.minibuffer().is_some(), "rebase Ivy prompt did not open");
            let minibuffer = editor.minibuffer().expect("Ivy prompt");
            assert_eq!(minibuffer.candidates.iter().map(|candidate| candidate.text.as_str()).collect::<Vec<_>>(), prompt["candidate_lines"].as_array().expect("candidates").iter().map(|line| line.as_str().unwrap()).collect::<Vec<_>>());
            assert_eq!(minibuffer.display_prompt, prompt["display_prompt"].as_str().expect("display prompt"));
            assert_eq!(minibuffer.candidates.iter().find(|candidate| candidate.selected).map(|candidate| candidate.text.as_str()), prompt["selected"].as_str());
            assert_windows(&editor, prompt); key(&mut editor, "RET");
        }
        assert_eq!(editor.echo_message(), "Running git rebase --autostash origin/main");
        wait_for_status(&mut editor);
        assert_snapshot(&editor, final_snapshot);
        assert_eq!(editor.echo_message(), "Git finished");
        assert_eq!(repository.git_output(&["log", "--all", "--decorate=short", "--format=%h%d %s"]), final_snapshot["decorated_log"].as_str().expect("decorated log"));
    }
}

#[test]
fn conflicting_rebases_replay_stopped_status_popup_abort_and_skip() {
    let popup_case = recorded("conflicting rebase abort");
    let popup_template = popup_case["snapshots"].as_array().expect("snapshots").iter().find(|snapshot| snapshot["label"] == "rebase-actions-popup").expect("stopped rebase popup recording");
    for (name, action, outcome) in [
        ("conflicting rebase abort", "a", "aborted"),
        ("conflicting rebase skip", "s", "skipped"),
    ] {
        let case = recorded(name);
        let snapshots = case["snapshots"].as_array().expect("snapshots");
        let stopped = snapshots.iter().find(|snapshot| snapshot["label"] == "rebase-stopped").expect("stopped rebase");
        // The recorder captures this common transient only in the abort case;
        // its status window name remains specific to each fixture repository.
        let mut popup = popup_template.clone();
        popup["windows"][0]["buffer"] = stopped["windows"][0]["buffer"].clone();
        let final_snapshot = snapshots.iter().find(|snapshot| snapshot["label"] == outcome).expect("sequencer outcome");
        let repository = MagitReplayRepo::from_setup_commands(stopped["setup_commands"].as_array().expect("setup")).expect("replay repository");
        let mut buffer = Buffer::new(); buffer.set_default_directory(Some(repository.root().to_path_buf()));
        let mut editor = Editor::new(buffer).expect("editor"); editor.set_process_environment(repository.environment());
        key(&mut editor, "C-c"); key(&mut editor, "g"); wait_for_status(&mut editor);

        key(&mut editor, "r"); wait_for(&mut editor, |editor| editor.transient_popup().is_some(), "rebase popup did not open"); key(&mut editor, "u");
        wait_for(&mut editor, |editor| editor.git_live_count() == 0, "conflicting rebase did not stop");
        assert_snapshot(&editor, stopped);
        assert_eq!(editor.echo_message(), case["messages"].as_array().expect("messages")[6].as_str().expect("rebase failure"));

        key(&mut editor, "r"); wait_for(&mut editor, |editor| editor.transient_popup().is_some(), "stopped rebase popup did not open");
        let (text, faces) = editor.transient_popup().expect("stopped rebase popup");
        assert_eq!(text, popup["transient"]["text"].as_str().expect("popup text"));
        assert_eq!(faces.into_iter().map(|face| (face.start, face.end, face.face.to_owned())).collect::<Vec<_>>(), popup["transient"]["faces"].as_array().expect("popup faces").iter().map(|face| (face[0].as_u64().unwrap() as usize, face[1].as_u64().unwrap() as usize, face[2].as_str().unwrap().to_owned())).collect::<Vec<_>>());
        assert_windows(&editor, &popup);
        key(&mut editor, action);
        if action == "a" { key(&mut editor, "y"); }
        wait_for_status(&mut editor);
        assert_snapshot(&editor, final_snapshot);
        assert_eq!(editor.echo_message(), "Git finished");
        assert_eq!(repository.git_output(&["log", "--all", "--decorate=short", "--format=%h%d %s"]), final_snapshot["decorated_log"].as_str().expect("decorated log"));
    }
}

#[test]
fn recorded_interactive_rebases_replay_todo_edits_and_cancel() {
    for (name, final_label) in [
        ("interactive rebase edit todo", "rebased"),
        ("interactive rebase cancel todo", "cancelled"),
    ] {
        let case = recorded(name);
        let snapshots = case["snapshots"].as_array().expect("snapshots");
        let select = snapshots.iter().find(|snapshot| snapshot["label"] == "select-commits").expect("selection snapshot");
        assert!(snapshots.iter().any(|snapshot| snapshot["label"] == final_label), "final snapshot");
        let repository = MagitReplayRepo::from_setup_commands(select["setup_commands"].as_array().expect("setup")).expect("replay repository");
        let mut buffer = Buffer::new();
        buffer.set_default_directory(Some(repository.root().to_path_buf()));
        let mut editor = Editor::new(buffer).expect("editor");
        editor.set_process_environment(repository.environment());
        key(&mut editor, "C-c"); key(&mut editor, "g"); wait_for_status(&mut editor);
        key(&mut editor, "r"); wait_for(&mut editor, |editor| editor.transient_popup().is_some(), "rebase popup did not open"); key(&mut editor, "i");
        wait_for(&mut editor, |editor| editor.buffer().name().starts_with("magit-log-select:"), "interactive rebase commit selection did not open");
        assert_snapshot(&editor, select);
        key(&mut editor, "C-n"); key(&mut editor, "C-n"); key(&mut editor, "C-c"); key(&mut editor, "C-c");
        let todo = snapshots.iter().find(|snapshot| snapshot["label"] == "todo").expect("todo snapshot");
        wait_for(&mut editor, |editor| editor.buffer().name() == "git-rebase-todo", "interactive todo did not open");
        assert_todo_snapshot(&editor, todo);
        if name == "interactive rebase edit todo" {
            let snapshot = |label: &str| snapshots.iter().find(|snapshot| snapshot["label"] == label).expect("recorded snapshot");
            key(&mut editor, "M-n"); assert_todo_snapshot(&editor, snapshot("moved-down"));
            key(&mut editor, "s"); assert_todo_snapshot(&editor, snapshot("squash"));
            key(&mut editor, "n"); key(&mut editor, "k"); assert_todo_snapshot(&editor, snapshot("drop"));
            key(&mut editor, "C-c"); key(&mut editor, "C-c");
            wait_for(&mut editor, |editor| editor.buffer().name() == "COMMIT_EDITMSG", "squash message did not open");
            assert_contents_windows_point(&editor, snapshot("squash-message"), "squash message contents");
            key(&mut editor, "C-c"); key(&mut editor, "C-c");
        } else {
            key(&mut editor, "C-c"); key(&mut editor, "C-k");
        }
        wait_for_status(&mut editor);
        let final_snapshot = snapshots.iter().find(|snapshot| snapshot["label"] == final_label).expect("final snapshot");
        assert_snapshot(&editor, final_snapshot);
        assert_eq!(editor.echo_message(), "Git finished");
        assert_eq!(repository.git_output(&["log", "--all", "--decorate=short", "--format=%h%d %s"]), final_snapshot["decorated_log"].as_str().expect("decorated log"));
    }
}

#[test]
fn interactive_rebase_selector_quit_restores_status_and_leaves_workflow_free() {
    for quit in [["C-c", "C-k"].as_slice(), ["q"].as_slice()] {
        let repository = GitRepo::new();
        fs::write(repository.root().join("tracked.txt"), "base\n").expect("write base");
        repository.git(&["add", "tracked.txt"]);
        repository.git(&["commit", "-m", "base"]);
        fs::write(repository.root().join("tracked.txt"), "one\n").expect("write first change");
        repository.git(&["commit", "-am", "one"]);

        let mut editor = editor_for(&repository);
        let windows_before_select = editor.window_snapshots();
        let head_before_select = repository.git_output(&["rev-parse", "HEAD"]);
        key(&mut editor, "r");
        wait_for(&mut editor, |editor| editor.transient_popup().is_some(), "rebase popup did not open");
        key(&mut editor, "i");
        wait_for(&mut editor, |editor| editor.buffer().name().starts_with("magit-log-select:"), "interactive rebase selector did not open");
        key(&mut editor, "C->");
        for notation in quit { key(&mut editor, notation); }

        assert!(editor.buffer().name().starts_with("magit: "), "selector quit must restore the status buffer, got {}", editor.buffer().name());
        assert_eq!(editor.window_snapshots(), windows_before_select, "selector quit must restore the status windows");
        assert_eq!(repository.git_output(&["rev-parse", "HEAD"]), head_before_select, "selector quit must not change HEAD");
        assert!(repository.git_output(&["status", "--porcelain"]).is_empty(), "selector quit must not change the repository");

        fs::write(repository.root().join("tracked.txt"), "two\n").expect("write stage target");
        key(&mut editor, "g");
        wait_for_status(&mut editor);
        assert!(editor.goto_magit_section("file", "tracked.txt").is_some(), "status must expose the stage target");
        key(&mut editor, "s");
        wait_for_status(&mut editor);
        assert_eq!(repository.git_output(&["diff", "--cached", "--name-only"]), "tracked.txt\n", "a following stage must run, proving the workflow lock is free");
        key(&mut editor, "i");
        wait_for(&mut editor, |editor| editor.transient_popup().is_some(), "status i must open the ignore popup after selector quit");
        key(&mut editor, "C-g");
    }
}

#[test]
fn rebase_transient_arguments_reach_interactive_commands_and_i_infix_makes_targets_interactive() {
    let case = recorded("interactive rebase cancel todo");
    let snapshots = case["snapshots"].as_array().expect("snapshots");
    let select = snapshots.iter().find(|snapshot| snapshot["label"] == "select-commits").expect("selection snapshot");

    // `r i` is a suffix, but it must retain every transient infix rather than
    // reconstructing a fixed `--autostash` command.
    let repository = MagitReplayRepo::from_setup_commands(select["setup_commands"].as_array().expect("setup")).expect("replay repository");
    let mut buffer = Buffer::new();
    buffer.set_default_directory(Some(repository.root().to_path_buf()));
    let mut editor = Editor::new(buffer).expect("editor");
    editor.set_process_environment(repository.environment());
    key(&mut editor, "C-c"); key(&mut editor, "g"); wait_for_status(&mut editor);
    key(&mut editor, "r"); wait_for(&mut editor, |editor| editor.transient_popup().is_some(), "rebase popup did not open");
    key(&mut editor, "-"); key(&mut editor, "A"); // turn the default --autostash off
    key(&mut editor, "-"); key(&mut editor, "k"); // retain a non-default argument
    key(&mut editor, "i");
    wait_for(&mut editor, |editor| editor.buffer().name().starts_with("magit-log-select:"), "interactive rebase selector did not open");
    key(&mut editor, "C-c"); key(&mut editor, "C-c");
    wait_for(&mut editor, |editor| editor.buffer().name() == "git-rebase-todo", "interactive rebase todo did not open");
    key(&mut editor, "C-c"); key(&mut editor, "C-k");
    wait_for_status(&mut editor);
    let process = editor.buffer_names().into_iter().find(|name| name.starts_with("magit-process: ")).expect("rebase process buffer");
    assert!(editor.switch_to_buffer(&process), "select rebase process buffer");
    let process = editor.buffer().contents();
    assert!(process.contains("rebase --keep-empty --interactive"), "toggled transient args reach git argv: {process}");
    assert!(!process.contains("--autostash"), "disabled transient default stays disabled: {process}");

    // `-i` is equivalent to the interactive suffix for all target suffixes.
    let upstream_case = recorded("rebase onto upstream");
    let upstream = upstream_case["snapshots"].as_array().expect("snapshots").iter()
        .find(|snapshot| snapshot["label"] == "rebased-onto-upstream").expect("upstream setup");
    let repository = MagitReplayRepo::from_setup_commands(upstream["setup_commands"].as_array().expect("setup")).expect("replay repository");
    let mut buffer = Buffer::new();
    buffer.set_default_directory(Some(repository.root().to_path_buf()));
    let mut editor = Editor::new(buffer).expect("editor");
    editor.set_process_environment(repository.environment());
    key(&mut editor, "C-c"); key(&mut editor, "g"); wait_for_status(&mut editor);
    key(&mut editor, "r"); wait_for(&mut editor, |editor| editor.transient_popup().is_some(), "rebase popup did not open");
    key(&mut editor, "-"); key(&mut editor, "i"); key(&mut editor, "u");
    wait_for(&mut editor, |editor| editor.buffer().name() == "git-rebase-todo", "r -i u must open the todo through the waiting editor");
}

#[test]
fn conflicting_rebase_resolve_and_continue_replay() {
    let case = recorded("conflicting rebase resolve and continue");
    let snapshots = case["snapshots"].as_array().expect("snapshots");
    let snapshot = |label: &str| snapshots.iter().find(|snapshot| snapshot["label"] == label).expect("recorded snapshot");
    let stopped = snapshot("rebase-stopped");
    let resolved = snapshot("resolved-and-staged");
    let message = snapshot("continue-message");
    let continued = snapshot("continued");
    let repository = MagitReplayRepo::from_setup_commands(stopped["setup_commands"].as_array().expect("setup")).expect("replay repository");
    let mut buffer = Buffer::new();
    buffer.set_default_directory(Some(repository.root().to_path_buf()));
    let mut editor = Editor::new(buffer).expect("editor");
    editor.set_process_environment(repository.environment());
    key(&mut editor, "C-c"); key(&mut editor, "g"); wait_for_status(&mut editor);

    key(&mut editor, "r"); wait_for(&mut editor, |editor| editor.transient_popup().is_some(), "rebase popup did not open"); key(&mut editor, "u");
    wait_for(&mut editor, |editor| editor.git_live_count() == 0, "conflicting rebase did not stop");
    assert_snapshot(&editor, stopped);
    assert_eq!(editor.echo_message(), case["messages"].as_array().expect("messages")[6].as_str().expect("rebase failure"));

    fs::write(repository.root().join("conflict.txt"), "base\nremote\nlocal\n").expect("resolve conflict");
    let staged = Command::new("git").args(["add", "conflict.txt"]).current_dir(repository.root())
        .env_clear().envs(repository.environment()).status().expect("stage resolution");
    assert!(staged.success(), "stage resolution");
    key(&mut editor, "g"); wait_for_status(&mut editor);
    assert_eq!(editor.buffer().contents(), resolved["contents"].as_str().expect("resolved contents"));

    // `split-window` divides the 39 ordinary rows (frame rows 1..40) with
    // `ceiling`, yielding a boundary at row 21.  The wrapping echo message
    // then removes one row from the bottom window only.
    editor.set_frame_size(80, 40);
    key(&mut editor, "r"); wait_for(&mut editor, |editor| editor.transient_popup().is_some(), "stopped rebase popup did not open"); key(&mut editor, "r");
    wait_for(&mut editor, |editor| editor.buffer().name() == "COMMIT_EDITMSG", "continue message did not open");
    assert_eq!(editor.buffer().contents(), message["contents"].as_str().expect("message contents"));
    let windows = editor.window_layout(80, 40);
    assert_eq!(windows.iter().map(|window| window.edges).collect::<Vec<_>>(), vec![[0, 1, 80, 21], [0, 21, 80, 39]]);
    assert!(windows[0].selected, "the commit-message window remains selected after splitting");
    editor.set_frame_size(80, 24);

    key(&mut editor, "C-c"); key(&mut editor, "C-c");
    wait_for_status(&mut editor);
    assert_snapshot(&editor, continued);
    assert_eq!(editor.echo_message(), "Git finished");
    assert_eq!(repository.git_output(&["log", "--all", "--decorate=short", "--format=%h%d %s"]), continued["decorated_log"].as_str().expect("decorated log"));
}
