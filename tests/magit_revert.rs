mod support;

use std::{fs, str::FromStr, thread, time::{Duration, Instant}};

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::Key};
use serde_json::Value;
use support::git_repo::MagitReplayRepo;

fn recorded(name: &str) -> Value {
    serde_json::from_str::<Vec<Value>>(
        &fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/magit-rebase.json"))
            .expect("read rebase recording"),
    )
    .expect("parse rebase recording")
    .into_iter()
    .find(|case| case["name"] == name)
    .expect("revert case")
}

fn key(editor: &mut Editor, notation: &str) {
    editor.handle_key(Key::from_str(notation).expect("recorded key"));
}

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

fn wait_for_log(editor: &mut Editor) {
    wait_for(editor, |editor| editor.git_live_count() == 0 && editor.buffer().name().starts_with("magit-log: "), "log did not finish");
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

fn assert_snapshot(editor: &Editor, snapshot: &Value) {
    assert_eq!(editor.buffer().contents(), snapshot["contents"].as_str().expect("contents"));
    assert_windows(editor, snapshot);
    let selected = snapshot["windows"].as_array().expect("windows").iter().find(|window| window["selected"] == true).expect("selected window");
    assert_eq!(editor.buffer().point_char_index(), selected["point"].as_u64().expect("point") as usize - 1);
    if snapshot["section"].is_object() {
        let section_type = snapshot["section"]["type"].as_str().expect("section type").to_owned();
        let section_value = snapshot["section"]["value"].as_str().expect("section value").to_owned();
        assert_eq!(editor.magit_section_at_point(), Some((section_type, section_value)));
    }
}

fn editor_for(repository: &MagitReplayRepo) -> Editor {
    let mut buffer = Buffer::new();
    buffer.set_default_directory(Some(repository.root().to_path_buf()));
    let mut editor = Editor::new(buffer).expect("editor");
    editor.set_process_environment(repository.environment());
    key(&mut editor, "C-c"); key(&mut editor, "g"); wait_for_status(&mut editor);
    editor
}

#[test]
fn revert_selected_log_commit_replays_every_recorded_label() {
    let case = recorded("revert selected log commit");
    let snapshots = case["snapshots"].as_array().expect("snapshots");
    let snapshot = |label: &str| snapshots.iter().find(|snapshot| snapshot["label"] == label).expect("recorded snapshot");
    let log = snapshot("log");
    let repository = MagitReplayRepo::from_setup_commands(log["setup_commands"].as_array().expect("setup")).expect("replay repository");
    let mut editor = editor_for(&repository);

    key(&mut editor, "l"); key(&mut editor, "l"); wait_for_log(&mut editor);
    assert_snapshot(&editor, log);
    // The recording invokes V at the final character of the selected commit's subject.
    key(&mut editor, "C-e");

    key(&mut editor, "V"); wait_for(&mut editor, |editor| editor.transient_popup().is_some(), "revert popup did not open"); key(&mut editor, "V");
    let prompt = snapshot("revert-prompt");
    wait_for(&mut editor, |editor| editor.minibuffer().is_some(), "revert commit prompt did not open");
    let minibuffer = editor.minibuffer().expect("Ivy prompt");
    assert_eq!(minibuffer.display_prompt, prompt["display_prompt"].as_str().expect("display prompt"));
    assert_eq!(minibuffer.candidates.iter().map(|candidate| candidate.text.as_str()).collect::<Vec<_>>(), prompt["candidate_lines"].as_array().expect("candidates").iter().map(|line| line.as_str().expect("candidate")).collect::<Vec<_>>());
    assert_eq!(minibuffer.candidates.iter().find(|candidate| candidate.selected).map(|candidate| candidate.text.as_str()), prompt["selected"].as_str());
    assert_windows(&editor, prompt);
    key(&mut editor, "RET");

    let message = snapshot("revert-message");
    wait_for(&mut editor, |editor| editor.buffer().name() == "COMMIT_EDITMSG", "revert message did not open");
    assert_snapshot(&editor, message);
    key(&mut editor, "C-c"); key(&mut editor, "C-c");
    wait_for_log(&mut editor);
    assert_snapshot(&editor, snapshot("reverted"));
    assert_eq!(editor.echo_message(), "Git finished");
    assert!(repository.git_output(&["log", "-1", "--format=%s"]).contains("Revert \"add second line\""));
}

fn editor_with_revert_in_progress() -> (MagitReplayRepo, Editor, String, String) {
    let case = recorded("revert unstaged hunk");
    let hunk = case["snapshots"].as_array().expect("snapshots").iter().find(|snapshot| snapshot["label"] == "hunk").expect("hunk snapshot");
    let repository = MagitReplayRepo::from_setup_commands(hunk["setup_commands"].as_array().expect("setup")).expect("replay repository");
    let mut editor = editor_for(&repository);
    editor.goto_magit_section("file", "tracked.txt").expect("tracked file section");
    key(&mut editor, "TAB");
    let point = hunk["windows"].as_array().expect("windows")[0]["point"].as_u64().expect("point") as usize - 1;
    editor.goto_char(point - 1).expect("point before recorded hunk point");
    key(&mut editor, "C-f");
    let worktree_before_revert = fs::read_to_string(repository.root().join("tracked.txt")).expect("read pre-revert worktree");
    let index_before_revert = repository.git_output(&["diff", "--cached", "--"]);
    key(&mut editor, "V");
    wait_for(&mut editor, |editor| editor.transient_popup().is_some(), "revert popup did not open");
    key(&mut editor, "v");
    wait_for(&mut editor, |editor| editor.minibuffer().is_some(), "revert changes prompt did not open");
    key(&mut editor, "RET");
    wait_for_status(&mut editor);
    assert!(repository.root().join(".git/REVERT_HEAD").exists(), "V v must leave Git's revert sequencer active");
    (repository, editor, worktree_before_revert, index_before_revert)
}

#[test]
fn revert_in_progress_popup_actions_use_the_sequencer_and_release_the_workflow_lock() {
    let (repository, mut editor, worktree_before_revert, index_before_revert) = editor_with_revert_in_progress();
    key(&mut editor, "V");
    wait_for(&mut editor, |editor| editor.transient_popup().is_some(), "revert sequencer popup did not open");
    assert_eq!(editor.transient_popup().expect("revert sequencer popup").0, "Actions\n V Continue\n s Skip\n a Abort\n");
    key(&mut editor, "a");
    wait_for_status(&mut editor);
    assert!(!repository.root().join(".git/REVERT_HEAD").exists(), "abort clears REVERT_HEAD");
    assert_eq!(fs::read_to_string(repository.root().join("tracked.txt")).expect("read restored worktree"), worktree_before_revert, "abort restores the worktree");
    assert_eq!(repository.git_output(&["diff", "--cached", "--"]), index_before_revert, "abort restores the index");

    let (repository, mut editor, _, _) = editor_with_revert_in_progress();
    key(&mut editor, "V"); wait_for(&mut editor, |editor| editor.transient_popup().is_some(), "revert sequencer popup did not open"); key(&mut editor, "V");
    wait_for_status(&mut editor);
    assert!(!repository.root().join(".git/REVERT_HEAD").exists(), "continue clears REVERT_HEAD");
    fs::write(repository.root().join("after-continue.txt"), "workflow lock released\n").expect("write stage target");
    key(&mut editor, "g"); wait_for_status(&mut editor); editor.goto_magit_section("file", "after-continue.txt").expect("stage target"); key(&mut editor, "s"); wait_for_status(&mut editor);
    assert_eq!(repository.git_output(&["diff", "--cached", "--name-only"]), "after-continue.txt", "continue releases the workflow lock");

    let (repository, mut editor, _, _) = editor_with_revert_in_progress();
    key(&mut editor, "V"); wait_for(&mut editor, |editor| editor.transient_popup().is_some(), "revert sequencer popup did not open"); key(&mut editor, "s");
    wait_for_status(&mut editor);
    assert!(!repository.root().join(".git/REVERT_HEAD").exists(), "skip clears REVERT_HEAD");
}

#[test]
fn revert_unstaged_hunk_replays_every_recorded_label() {
    let case = recorded("revert unstaged hunk");
    let snapshots = case["snapshots"].as_array().expect("snapshots");
    let snapshot = |label: &str| snapshots.iter().find(|snapshot| snapshot["label"] == label).expect("recorded snapshot");
    let hunk = snapshot("hunk");
    let repository = MagitReplayRepo::from_setup_commands(hunk["setup_commands"].as_array().expect("setup")).expect("replay repository");
    let mut editor = editor_for(&repository);
    editor.goto_magit_section("file", "tracked.txt").expect("tracked file section");
    key(&mut editor, "TAB");
    let point = hunk["windows"].as_array().expect("windows")[0]["point"].as_u64().expect("point") as usize - 1;
    editor.goto_char(point - 1).expect("point before recorded hunk point");
    key(&mut editor, "C-f");
    assert_snapshot(&editor, hunk);

    key(&mut editor, "V"); wait_for(&mut editor, |editor| editor.transient_popup().is_some(), "revert popup did not open"); key(&mut editor, "v");
    let prompt = snapshot("revert-prompt");
    wait_for(&mut editor, |editor| editor.minibuffer().is_some(), "revert changes prompt did not open");
    let minibuffer = editor.minibuffer().expect("Ivy prompt");
    assert_eq!(minibuffer.display_prompt, prompt["display_prompt"].as_str().expect("display prompt"));
    assert_eq!(minibuffer.candidates.iter().map(|candidate| candidate.text.as_str()).collect::<Vec<_>>(), prompt["candidate_lines"].as_array().expect("candidates").iter().map(|line| line.as_str().expect("candidate")).collect::<Vec<_>>());
    assert_eq!(minibuffer.candidates.iter().find(|candidate| candidate.selected).map(|candidate| candidate.text.as_str()), prompt["selected"].as_str());
    assert_windows(&editor, prompt);
    key(&mut editor, "RET");
    wait_for_status(&mut editor);
    let staged_diff = repository.git_output(&["diff", "--cached", "--no-ext-diff", "--unified=3"]);
    assert!(staged_diff.contains("diff --git a/revert.txt b/revert.txt\n"), "the staged reverse patch names revert.txt: {staged_diff:?}");
    assert!(staged_diff.contains("+++ b/revert.txt\n"), "the staged reverse patch has a new-side revert.txt path: {staged_diff:?}");
    assert!(staged_diff.contains("@@ -1,2 +1 @@\n first\n-second"), "the staged reverse patch contains the recorded hunk: {staged_diff:?}");
    assert_snapshot(&editor, snapshot("reverted"));
    assert_eq!(fs::read_to_string(repository.root().join("tracked.txt")).expect("read unrelated worktree change"), "base\nunstaged hunk\n");
}
