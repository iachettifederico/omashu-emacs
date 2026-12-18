mod support;

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::Key, render::{bottom_area_layout, layout_frame_windows}};
use serde_json::Value;
use std::{
    fs,
    str::FromStr,
    thread,
    time::{Duration, Instant},
};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use support::git_repo::{GitRepo, MagitReplayRepo};

fn editor_at(repo: &GitRepo) -> Editor {
    repo.git(&["config", "user.name", "Test Author"]);
    repo.git(&["config", "user.email", "test@example.invalid"]);
    let mut buffer = Buffer::new();
    buffer.set_default_directory(Some(repo.root().to_path_buf()));
    let mut editor = Editor::new(buffer).unwrap();
    editor.set_process_environment(repo.environment());
    editor.run_command_by_name("magit-status").unwrap();
    wait_for_git(&mut editor);
    editor
}
fn key(editor: &mut Editor, notation: &str) {
    editor.handle_key(Key::from_str(notation).unwrap());
}
fn keys(editor: &mut Editor, text: &str) {
    for character in text.chars() { key(editor, &character.to_string()); }
}
fn poll_until(editor: &mut Editor, what: &str, mut done: impl FnMut(&Editor) -> bool) {
    let until = Instant::now() + Duration::from_secs(5);
    while Instant::now() < until {
        editor.poll_processes();
        if done(editor) { return; }
        thread::sleep(Duration::from_millis(5));
    }
    panic!("{what} did not happen; echo: {}", editor.echo_message());
}
fn wait_for_git(editor: &mut Editor) { poll_until(editor, "git work finishing", |editor| editor.git_live_count() == 0); }
/// `c c` runs `git commit`, whose waiting editor hands COMMIT_EDITMSG over asynchronously.
fn open_commit_buffer(editor: &mut Editor) {
    key(editor, "c");
    key(editor, "c");
    poll_until(editor, "COMMIT_EDITMSG opening", |editor| editor.buffer().name() == "COMMIT_EDITMSG");
}
fn staged_repo() -> GitRepo {
    let repo = GitRepo::new();
    std::fs::write(repo.root().join("file"), "one\n").unwrap();
    repo.git(&["add", "file"]);
    repo.git(&["commit", "-m", "initial"]);
    std::fs::write(repo.root().join("file"), "two\n").unwrap();
    repo.git(&["add", "file"]);
    repo
}

/// The desktop uses these two public rendering boundaries to position the selected
/// window cursor and its mode-line line number.
fn selected_drawn_point(editor: &Editor) -> (usize, usize) {
    let bottom = bottom_area_layout(24, "", None);
    let frame = layout_frame_windows(80, 24, &bottom, editor.render_window_inputs(80, bottom.buffer_rows));
    let window = frame.windows.into_iter().find(|window| window.selected).expect("selected rendered window");
    let (row, column, _) = window.cursor.expect("selected window cursor");
    (row - window.edges[1], column - window.gutter_columns)
}

#[test]
fn commit_message_cursor_tracks_typing_through_the_rendering_boundary() {
    let repo = staged_repo();
    let mut editor = editor_at(&repo);
    open_commit_buffer(&mut editor);
    keys(&mut editor, "abc");

    assert_eq!(selected_drawn_point(&editor), (0, 3), "COMMIT_EDITMSG cursor is on line 1, column 3");

    let mut control = Editor::new(Buffer::new()).expect("plain editor");
    keys(&mut control, "abc");
    assert_eq!(selected_drawn_point(&control), (0, 3), "plain buffers keep the selected window point synchronized");
    key(&mut editor, "C-c"); key(&mut editor, "C-k");
    wait_for_git(&mut editor);
}

#[test]
fn commit_cancel_never_creates_a_commit() {
    let repo = staged_repo();
    let before = repo.git_output(&["rev-parse", "HEAD"]);
    let mut editor = editor_at(&repo);
    let status_windows = editor.window_snapshots();
    open_commit_buffer(&mut editor);
    assert!(editor.buffer().contents().contains("# Please enter the commit message"), "git's template is shown");
    keys(&mut editor, "typed");
    key(&mut editor, "C-c");
    key(&mut editor, "C-k");
    assert_eq!(editor.buffer().name(), status_windows[0].buffer, "the status buffer is back at once");
    assert_eq!(editor.echo_message(), "Commit canceled");
    wait_for_git(&mut editor);
    assert_eq!(repo.git_output(&["rev-parse", "HEAD"]), before, "no commit");
    assert_eq!(editor.echo_message(), "Commit canceled", "git's non-zero exit is not reported as an error");
    let windows: Vec<_> = editor.window_snapshots().into_iter().map(|window| window.buffer).collect();
    assert_eq!(windows, [status_windows[0].buffer.clone()], "COMMIT_EDITMSG and the diff window are gone");
}

#[cfg(unix)]
#[test]
fn failing_pre_commit_hook_cleans_up_the_unopened_waiting_editor_and_releases_the_lock() {
    let repo = staged_repo();
    let before = repo.git_output(&["rev-parse", "HEAD"]);
    fs::write(repo.root().join("later.txt"), "stage after failed commit\n").unwrap();
    let hook = repo.root().join(".git/hooks/pre-commit");
    fs::write(&hook, "#!/bin/sh\necho 'error: pre-commit refused' >&2\nexit 1\n").unwrap();
    let mut permissions = fs::metadata(&hook).unwrap().permissions();
    permissions.set_mode(0o755); fs::set_permissions(&hook, permissions).unwrap();
    let mut editor = editor_at(&repo);
    let status_windows = editor.window_snapshots();
    key(&mut editor, "c"); key(&mut editor, "c");
    poll_until(&mut editor, "pre-commit failure", |editor| editor.git_live_count() == 0 && editor.echo_message().starts_with("Git error: pre-commit refused [Type $ to see #<buffer magit-process:"));
    assert_eq!(repo.git_output(&["rev-parse", "HEAD"]), before, "hook failure must not commit");
    assert_eq!(editor.buffer().name(), status_windows[0].buffer, "pre-commit failure must not open COMMIT_EDITMSG");
    assert_eq!(editor.window_snapshots().len(), 1, "pre-commit failure must leave no editor windows");
    editor.goto_magit_section("file", "later.txt").unwrap(); key(&mut editor, "s");
    poll_until(&mut editor, "stage after failed commit", |_| repo.git_output(&["diff", "--cached", "--name-only"]) == "file\nlater.txt\n");
}

#[cfg(unix)]
#[test]
fn failing_commit_msg_hook_cleans_up_the_editor_and_releases_the_lock() {
    // The waiting-editor channel lives in the process temp dir; this test doesn't change TMPDIR
    // (process-global, it races sibling tests), so channel cleanup is proven by the session ending.
    let repo = staged_repo(); let before = repo.git_output(&["rev-parse", "HEAD"]);
    fs::write(repo.root().join("later.txt"), "stage after failed commit\n").unwrap();
    let hook = repo.root().join(".git/hooks/commit-msg");
    fs::write(&hook, "#!/bin/sh\necho 'error: commitlint refused' >&2\nexit 1\n").unwrap();
    let mut permissions = fs::metadata(&hook).unwrap().permissions(); permissions.set_mode(0o755); fs::set_permissions(&hook, permissions).unwrap();
    let mut editor = editor_at(&repo); let status_windows = editor.window_snapshots(); open_commit_buffer(&mut editor);
    keys(&mut editor, "message"); key(&mut editor, "C-c"); key(&mut editor, "C-c");
    poll_until(&mut editor, "commit-msg failure", |editor| editor.git_live_count() == 0 && editor.echo_message().starts_with("Git error: commitlint refused [Type $ to see #<buffer magit-process:"));
    assert_eq!(repo.git_output(&["rev-parse", "HEAD"]), before); assert_eq!(editor.buffer().name(), status_windows[0].buffer); assert_eq!(editor.window_snapshots().len(), 1);
    editor.goto_magit_section("file", "later.txt").unwrap(); key(&mut editor, "s"); poll_until(&mut editor, "stage after failed commit", |_| repo.git_output(&["diff", "--cached", "--name-only"]) == "file\nlater.txt\n");
}

#[test]
fn commit_diff_window_shows_staged_changes() {
    let repo = staged_repo();
    let mut editor = editor_at(&repo);
    open_commit_buffer(&mut editor);
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        editor.poll_processes();
        let diff = editor.window_snapshots().into_iter().find(|window| window.buffer.starts_with("magit-diff: "))
            .map(|window| { editor.select_or_create_buffer(&window.buffer); editor.buffer().contents().to_owned() });
        if let Some(diff) = diff.filter(|diff| diff.starts_with("1 file changed")) {
            assert_eq!(diff, "1 file changed, 1 insertion(+), 1 deletion(-)\nfile | 2 +-\n\nmodified   file\n@@ -1 +1 @@\n-one\n+two\n\n");
            editor.select_or_create_buffer("COMMIT_EDITMSG");
            key(&mut editor, "C-c"); key(&mut editor, "C-k");
            wait_for_git(&mut editor);
            return;
        }
        thread::sleep(Duration::from_millis(5));
    }
    panic!("commit diff did not finish: {}", editor.echo_message());
}

#[test]
fn commit_finishes_asynchronously_and_refreshes_status() {
    let repo = staged_repo();
    let mut editor = editor_at(&repo);
    open_commit_buffer(&mut editor);
    keys(&mut editor, "message");
    key(&mut editor, "C-c");
    key(&mut editor, "C-c");
    wait_for_git(&mut editor);
    wait_for_git(&mut editor);
    assert_eq!(repo.git_output(&["log", "-1", "--format=%B"]).trim_end(), "message", "git stripped the template comments");
    assert!(editor.buffer().contents().contains("Head:"), "status refreshed");
    assert!(!editor.buffer().contents().contains("Staged changes"), "the staged change was committed");
    assert!(!editor.echo_message().contains("upstream"), "a branch without upstream is not an error: {}", editor.echo_message());
}

#[test]
fn commit_all_argument_commits_unstaged_modifications() {
    let repo = GitRepo::new();
    fs::write(repo.root().join("file"), "one\n").unwrap();
    repo.git(&["add", "file"]);
    repo.git(&["commit", "-m", "initial"]);
    fs::write(repo.root().join("file"), "unstaged\n").unwrap();
    let mut editor = editor_at(&repo);
    key(&mut editor, "c");
    key(&mut editor, "-");
    key(&mut editor, "a");
    key(&mut editor, "c");
    poll_until(&mut editor, "COMMIT_EDITMSG opening", |editor| editor.buffer().name() == "COMMIT_EDITMSG");
    keys(&mut editor, "all");
    key(&mut editor, "C-c");
    key(&mut editor, "C-c");
    wait_for_git(&mut editor);
    assert_eq!(repo.git_output(&["log", "-1", "--format=%s"]).trim_end(), "all");
    assert_eq!(repo.git_output(&["show", "HEAD:file"]).trim_end(), "unstaged", "--all staged the modification");
    assert_eq!(repo.git_output(&["status", "--porcelain"]).trim_end(), "");
}

fn recorded_editor_case() -> Value {
    let recorded: Vec<Value> = serde_json::from_str(
        &fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/magit-transient.json")).unwrap(),
    ).unwrap();
    recorded.into_iter().find(|case| case["name"] == "commit editor template and summary limit").expect("recorded editor case")
}

fn window_layout(windows: &Value) -> Vec<(String, Vec<u64>, bool)> {
    windows.as_array().unwrap().iter().map(|window| (
        window["buffer"].as_str().unwrap().to_owned(),
        window["edges"].as_array().unwrap().iter().map(|edge| edge.as_u64().unwrap()).collect(),
        window["selected"].as_bool().unwrap(),
    )).collect()
}

fn actual_layout(editor: &Editor) -> Vec<(String, Vec<u64>, bool)> {
    editor.window_snapshots().into_iter().map(|window| (window.buffer, window.edges.iter().map(|edge| *edge as u64).collect(), window.selected)).collect()
}

/// Replays the recorded `c c` in real Emacs: git's own template (with --verbose, the default),
/// a 68-character summary kept on one line (git-commit-summary-max-length 1000), and the
/// message window above the diff window.  C-c C-k diverges per L3: the user's Emacs cancels.
#[test]
fn recorded_commit_editor_template_layout_and_cancel() {
    let case = recorded_editor_case();
    let snapshots = case["snapshots"].as_array().unwrap();
    let snapshot = |label: &str| snapshots.iter().find(|snapshot| snapshot["label"] == label).unwrap();
    let repository = MagitReplayRepo::from_setup_commands(snapshot("template")["setup_commands"].as_array().unwrap()).unwrap();
    let mut buffer = Buffer::new();
    buffer.set_default_directory(Some(repository.root().to_path_buf()));
    let mut editor = Editor::new(buffer).unwrap();
    editor.set_process_environment(repository.environment());
    editor.run_command_by_name("magit-status").unwrap();
    wait_for_git(&mut editor);
    let before = repository.git_output(&["rev-parse", "HEAD"]);
    open_commit_buffer(&mut editor);
    assert_eq!(editor.buffer().contents(), snapshot("template")["contents"].as_str().unwrap(), "git's template");
    keys(&mut editor, &"a".repeat(68));
    let long = snapshot("long-summary");
    assert_eq!(editor.buffer().contents(), long["contents"].as_str().unwrap(), "long summary stays on its line");
    assert_eq!(long["commit_summary_max_length"], 1000);
    assert_eq!(actual_layout(&editor), window_layout(&long["windows"]), "message and diff windows");
    key(&mut editor, "C-c");
    key(&mut editor, "C-k");
    wait_for_git(&mut editor);
    assert_eq!(actual_layout(&editor), window_layout(&snapshot("cancelled")["windows"]), "status restored");
    assert_eq!(repository.git_output(&["rev-parse", "HEAD"]), before, "L3: cancel makes no commit");
}
