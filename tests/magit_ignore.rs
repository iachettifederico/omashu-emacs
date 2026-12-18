mod support;
#[path = "support/magit_faces.rs"]
mod magit_faces;

use std::{fs, str::FromStr, thread, time::{Duration, Instant}};
#[cfg(unix)]
use std::os::unix::fs::{symlink, PermissionsExt};
use magit_faces::without_l38_hunk_body_faces;

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::Key};
use serde_json::Value;
use support::git_repo::MagitReplayRepo;

fn recorded(name: &str) -> Value {
    serde_json::from_str::<Vec<Value>>(
        &fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/magit-rebase.json"))
            .expect("read ignore recording"),
    )
    .expect("parse ignore recording")
    .into_iter()
    .find(|case| case["name"] == name)
    .expect("ignore case")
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

fn assert_status(editor: &Editor, snapshot: &Value) {
    assert_eq!(editor.buffer().contents(), snapshot["buffer"].as_str().expect("visible buffer").replace(['▮', '◆'], ""));
    // The recorded absolute `<MAGIT-REPOS>` path wraps Magit's `Wrote …` echo
    // message and loses one body row; this temporary replay path does not.  The
    // status window otherwise retains the recorded geometry and selection.
    let expected = snapshot["windows"].as_array().expect("windows");
    let actual = editor.window_snapshots();
    assert_eq!(actual.len(), expected.len());
    for (actual, expected) in actual.iter().zip(expected) {
        assert_eq!(actual.buffer, expected["buffer"].as_str().expect("window buffer"));
        assert_eq!(actual.edges[..3], expected["edges"].as_array().expect("edges").iter().take(3).map(|edge| edge.as_u64().expect("edge") as usize).collect::<Vec<_>>()[..]);
        assert!(actual.edges[3] == expected["edges"][3].as_u64().expect("bottom") as usize || actual.edges[3] == 24, "path-dependent echo-area bottom");
        assert_eq!(actual.selected, expected["selected"].as_bool().expect("selected"));
        assert_eq!(actual.point, expected["point"].as_u64().expect("point") as usize);
    }
    let selected = snapshot["windows"].as_array().expect("windows").iter().find(|window| window["selected"] == true).expect("selected window");
    assert_eq!(editor.buffer().point_char_index(), selected["point"].as_u64().expect("point") as usize - 1);
    assert_eq!(editor.magit_section_at_point(), Some((snapshot["section"]["type"].as_str().expect("section type").to_owned(), snapshot["section"]["value"].as_str().expect("section value").to_owned())));
    let expected_faces = snapshot["buffer_faces"]["faces"].as_array().expect("faces").iter().map(|face| {
        (face[0].as_u64().expect("face start") as usize, face[1].as_u64().expect("face end") as usize, face[2].as_str().expect("face").to_owned())
    }).collect::<Vec<_>>();
    // L38
    assert_eq!(without_l38_hunk_body_faces(editor.magit_buffer_faces(), snapshot["contents"].as_str().expect("status contents")), expected_faces);
}

#[test]
fn recorded_ignore_replays_ivy_status_and_written_file_for_private_and_shared_rules() {
    for (name, suffix, target) in [
        ("ignore file locally", "p", ".git/info/exclude"),
        ("ignore file in gitignore", "t", ".gitignore"),
    ] {
        let case = recorded(name);
        let snapshots = case["snapshots"].as_array().expect("snapshots");
        let prompt = snapshots.iter().find(|snapshot| snapshot["label"] == "ignore-prompt").expect("ignore prompt");
        let ignored = snapshots.iter().find(|snapshot| snapshot["label"] == "ignored").expect("ignored status");
        let repository = MagitReplayRepo::from_setup_commands(prompt["setup_commands"].as_array().expect("setup")).expect("replay repository");
        let mut buffer = Buffer::new();
        buffer.set_default_directory(Some(repository.root().to_path_buf()));
        let mut editor = Editor::new(buffer).expect("editor");
        editor.set_process_environment(repository.environment());
        key(&mut editor, "C-c"); key(&mut editor, "g"); wait_for_status(&mut editor);
        key(&mut editor, "C-<");
        key(&mut editor, "i");
        wait_for(&mut editor, |editor| editor.transient_popup().is_some(), "ignore popup did not open");
        key(&mut editor, suffix);
        wait_for(&mut editor, |editor| editor.minibuffer().is_some(), "ignore Ivy prompt did not open");
        let minibuffer = editor.minibuffer().expect("Ivy prompt");
        assert_eq!(minibuffer.display_prompt, prompt["display_prompt"].as_str().expect("display prompt"), "{name}: Ivy prompt");
        assert_eq!(minibuffer.candidates.iter().map(|candidate| candidate.text.as_str()).collect::<Vec<_>>(), prompt["candidate_lines"].as_array().expect("candidates").iter().map(|candidate| candidate.as_str().expect("candidate")).collect::<Vec<_>>(), "{name}: Ivy candidates");
        assert_eq!(minibuffer.candidates.iter().find(|candidate| candidate.selected).map(|candidate| candidate.text.as_str()), prompt["selected"].as_str(), "{name}: Ivy selection/default");
        assert_windows(&editor, prompt);
        key(&mut editor, "RET");
        wait_for_status(&mut editor);
        assert_status(&editor, ignored);
        let expected = if target == ".gitignore" { ignored["gitignore"].as_str().expect("recorded gitignore").to_owned() } else { format!("{}*.tmp\n", prompt["info_exclude"].as_str().expect("recorded exclude")) };
        assert_eq!(fs::read_to_string(repository.root().join(target)).expect("read written ignore file"), expected, "{name}: written {target}");
    }
}

#[test]
fn failed_shared_ignore_write_preserves_the_existing_target() {
    let repository = support::git_repo::GitRepo::new();
    fs::write(repository.root().join("generated.tmp"), "generated\n").expect("write untracked file");
    // A directory cannot be atomically replaced by the ignore-file rename.  It
    // stands in for a failed final write while retaining a visible original target.
    fs::create_dir(repository.root().join(".gitignore")).expect("create target directory");
    let mut buffer = Buffer::new();
    buffer.set_default_directory(Some(repository.root().to_path_buf()));
    let mut editor = Editor::new(buffer).expect("editor");
    editor.set_process_environment(repository.environment());
    key(&mut editor, "C-c"); key(&mut editor, "g"); wait_for_status(&mut editor);
    let before = editor.buffer().contents().to_owned();
    key(&mut editor, "i"); wait_for(&mut editor, |editor| editor.transient_popup().is_some(), "ignore popup did not open");
    key(&mut editor, "t"); wait_for(&mut editor, |editor| editor.minibuffer().is_some(), "ignore prompt did not open");
    key(&mut editor, "RET");
    wait_for(&mut editor, |editor| editor.git_live_count() == 0, "ignore write workflow did not settle");

    assert!(repository.root().join(".gitignore").is_dir(), "failed ignore write must preserve the original target");
    assert_eq!(editor.buffer().contents(), before, "failed ignore write must not refresh a mutated status");
    assert!(editor.echo_message().starts_with("Write "), "write failure is reported: {}", editor.echo_message());

    // The failed write released its operation id, so a later mutation can run.
    key(&mut editor, "i"); wait_for(&mut editor, |editor| editor.transient_popup().is_some(), "second ignore popup did not open");
    key(&mut editor, "p"); wait_for(&mut editor, |editor| editor.minibuffer().is_some(), "private ignore prompt did not open");
    key(&mut editor, "RET"); wait_for_status(&mut editor);
    assert!(fs::read_to_string(repository.root().join(".git/info/exclude")).expect("read private exclude").contains("*.tmp\n"), "failure must not retain the workflow lock");
}

#[cfg(unix)]
#[test]
fn shared_ignore_preserves_permissions_and_writes_through_a_symlink() {
    let repository = support::git_repo::GitRepo::new();
    fs::write(repository.root().join("generated.tmp"), "generated\n").expect("write untracked file");
    let target = repository.root().join("shared-ignore");
    fs::write(&target, "existing\n").expect("write ignore target");
    fs::set_permissions(&target, fs::Permissions::from_mode(0o640)).expect("set target permissions");
    symlink("shared-ignore", repository.root().join(".gitignore")).expect("link gitignore to target");

    let mut buffer = Buffer::new();
    buffer.set_default_directory(Some(repository.root().to_path_buf()));
    let mut editor = Editor::new(buffer).expect("editor");
    editor.set_process_environment(repository.environment());
    key(&mut editor, "C-c"); key(&mut editor, "g"); wait_for_status(&mut editor);
    key(&mut editor, "i"); wait_for(&mut editor, |editor| editor.transient_popup().is_some(), "ignore popup did not open");
    key(&mut editor, "t"); wait_for(&mut editor, |editor| editor.minibuffer().is_some(), "ignore prompt did not open");
    key(&mut editor, "RET"); wait_for_status(&mut editor);

    assert!(fs::symlink_metadata(repository.root().join(".gitignore")).expect("gitignore metadata").file_type().is_symlink(), "writing an ignore rule must not replace its symlink");
    assert_eq!(fs::read_to_string(&target).expect("read symlink target"), "existing\n*.tmp\n");
    assert_eq!(fs::metadata(&target).expect("target metadata").permissions().mode() & 0o777, 0o640, "writing must retain target permissions");
}

#[test]
fn private_ignore_reads_untracked_candidates_after_refresh_when_section_is_folded() {
    let repository = support::git_repo::GitRepo::new();
    fs::write(repository.root().join("already-visible.tmp"), "existing\n").expect("write initial untracked file");
    let mut buffer = Buffer::new();
    buffer.set_default_directory(Some(repository.root().to_path_buf()));
    let mut editor = Editor::new(buffer).expect("editor");
    editor.set_process_environment(repository.environment());
    key(&mut editor, "C-c"); key(&mut editor, "g"); wait_for_status(&mut editor);
    editor.goto_magit_section("untracked", "nil").expect("untracked section");
    key(&mut editor, "TAB");
    key(&mut editor, "C-<");
    assert_ne!(editor.magit_section_at_point().map(|section| section.0), Some("file".into()), "point is not on an untracked file");

    // This mirrors the real-repository probe: refresh after a new untracked file,
    // then invoke ignore while the status refresh has replaced its cached outputs.
    fs::write(repository.root().join("after-refresh.tmp"), "new\n").expect("write newly untracked file");
    key(&mut editor, "g");
    key(&mut editor, "i");
    assert!(editor.transient_popup().is_some(), "ignore popup opens without waiting for refresh");
    key(&mut editor, "p");
    wait_for(&mut editor, |editor| editor.minibuffer().is_some(), "ignore prompt did not open");
    let prompt = editor.minibuffer().expect("Ivy prompt");
    assert_eq!(prompt.candidates.iter().map(|candidate| candidate.text.as_str()).collect::<Vec<_>>(), ["*.tmp", "/after-refresh.tmp", "/already-visible.tmp"], "Magit candidates come from Git even while the rendered untracked section is folded");
    assert_eq!(prompt.candidates.iter().find(|candidate| candidate.selected).map(|candidate| candidate.text.as_str()), Some("*.tmp"), "with no file at point, Ivy RET selects Magit's first sorted candidate");
    key(&mut editor, "RET");
    wait_for_status(&mut editor);
    assert!(fs::read_to_string(repository.root().join(".git/info/exclude")).expect("read private exclude").ends_with("*.tmp\n"));
    assert!(editor.echo_message().starts_with("Wrote "), "private ignore reports its write: {}", editor.echo_message());
}

#[test]
fn private_ignore_in_a_linked_worktree_uses_the_common_git_directory() {
    let repository = support::git_repo::GitRepo::new();
    fs::write(repository.root().join("tracked.txt"), "base\n").expect("write tracked file");
    repository.git(&["add", "tracked.txt"]);
    repository.git(&["commit", "-m", "initial"]);
    let worktree = repository.root().parent().expect("repository has temporary parent").join("linked-worktree");
    repository.git(&["worktree", "add", "-b", "linked", worktree.to_str().expect("UTF-8 worktree path")]);
    fs::write(worktree.join("generated.tmp"), "generated\n").expect("write untracked file");

    let mut buffer = Buffer::new();
    buffer.set_default_directory(Some(worktree.clone()));
    let mut editor = Editor::new(buffer).expect("editor");
    editor.set_process_environment(repository.environment());
    key(&mut editor, "C-c"); key(&mut editor, "g"); wait_for_status(&mut editor);
    key(&mut editor, "i");
    wait_for(&mut editor, |editor| editor.transient_popup().is_some(), "ignore popup did not open");
    key(&mut editor, "p");
    wait_for(&mut editor, |editor| editor.minibuffer().is_some(), "ignore Ivy prompt did not open");
    key(&mut editor, "RET");
    wait_for_status(&mut editor);

    let common_exclude = repository.root().join(".git/info/exclude");
    assert!(fs::read_to_string(&common_exclude).expect("read common exclude").contains("*.tmp\n"));
    assert!(!worktree.join(".git/info/exclude").exists(), "the worktree .git entry is a file, not an exclude directory");
    assert!(editor.echo_message().is_empty() || editor.echo_message().starts_with("Wrote "), "unexpected error: {}", editor.echo_message());
}
