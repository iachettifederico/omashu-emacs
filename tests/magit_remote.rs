mod support;

use std::{fs, process::Command, str::FromStr, thread, time::{Duration, Instant}};
use my_emacs::{buffer::Buffer, editor::Editor, keys::Key};
use serde_json::Value;
use support::git_repo::MagitReplayRepo;

fn recorded() -> Vec<Value> {
    serde_json::from_str(&fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/magit-remote.json")).expect("read remote recording"))
        .expect("parse remote recording with serde_json")
}
fn key(editor: &mut Editor, notation: &str) { editor.handle_key(Key::from_str(notation).expect("key")); }
fn visible(snapshot: &Value) -> String { snapshot["buffer"].as_str().expect("buffer").replace(['▮', '◆'], "") }
fn non_progress_process_lines(text: &str) -> String {
    const PROGRESS: [&str; 6] = ["Enumerating objects", "Counting objects", "Delta compression", "Compressing objects", "Writing objects", "Total "];
    text.lines().filter(|line| !PROGRESS.iter().any(|prefix| line.starts_with(prefix))).collect::<Vec<_>>().join("\n")
}
fn push_process(text: &str) -> &str { text.rfind("  1 git … push").map(|index| &text[index..]).unwrap_or(text) }
fn optional_git_output(repository: &MagitReplayRepo, arguments: &[&str]) -> String {
    let output = Command::new("git").args(arguments).current_dir(repository.root()).output().expect("run optional replay Git command");
    String::from_utf8_lossy(&output.stdout).trim_end().to_owned()
}
fn strip_ansi(text: &str) -> String {
    let mut output = String::new(); let mut escape = false;
    for character in text.chars() {
        if escape { if character == 'm' { escape = false; } }
        else if character == '\u{1b}' { escape = true; }
        else { output.push(character); }
    }
    output
}
/// Compares every face run (start, end, face) with the recording, not just their count.
fn assert_faces(faces: &[my_emacs::transient::FaceRun], transient: &Value, context: &str) {
    let actual: Vec<(u64, u64, String)> = faces.iter().map(|run| (run.start as u64, run.end as u64, run.face.to_string())).collect();
    let expected: Vec<(u64, u64, String)> = transient["faces"].as_array().expect("recorded faces").iter().map(|run| {
        (run[0].as_u64().unwrap(), run[1].as_u64().unwrap(), run[2].as_str().unwrap().to_owned())
    }).collect();
    assert_eq!(actual, expected, "{context}");
}

fn wait_popup(editor: &mut Editor) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        editor.poll_processes();
        if editor.transient_popup().is_some() { return; }
        thread::sleep(Duration::from_millis(5));
    }
    panic!("remote popup did not open: {}", editor.echo_message());
}
fn wait(editor: &mut Editor) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        editor.poll_processes();
        if editor.git_live_count() == 0 && editor.buffer().contents().starts_with("Head:") { return; }
        thread::sleep(Duration::from_millis(5));
    }
    panic!("remote Git did not finish: {}", editor.echo_message());
}
fn open_status(repository: &MagitReplayRepo) -> Editor {
    let mut buffer = Buffer::new();
    buffer.set_default_directory(Some(repository.root().to_path_buf()));
    let mut editor = Editor::new(buffer).expect("editor");
    editor.set_process_environment(repository.environment());
    for key_name in ["C-c", "g"] { key(&mut editor, key_name); }
    let request = editor.magit_status_request_id().expect("request");
    for (name, arguments) in [("status", &["-c", "core.quotepath=false", "status", "--porcelain=v1", "--branch"][..]), ("subject", &["log", "-1", "--format=%s"][..]), ("upstream-subject", &["log", "-1", "--format=%s", "@{upstream}"][..]), ("unstaged-diff", &["-c", "core.quotepath=false", "diff", "--no-ext-diff", "--unified=3"][..]), ("staged-diff", &["-c", "core.quotepath=false", "diff", "--cached", "--no-ext-diff", "--unified=3"][..]), ("stashes", &["stash", "list", "--format=%gd %s"][..]), ("unpushed", &["log", "--format=%h%x00%D%x00%s", "@{upstream}..HEAD"][..]), ("recent", &["log", "-10", "--format=%h%x00%D%x00%s"][..]), ("push-remotes", &["config", "--get-regexp", "^branch\\..*\\.pushRemote$"][..]), ("push-default", &["config", "--get", "remote.pushDefault"][..]), ("push-subject", &["log", "-1", "--format=%s", "@{push}"][..])] {
        let output = if matches!(name, "push-remotes" | "push-default" | "push-subject") { optional_git_output(repository, arguments) } else { repository.git_output(arguments) };
        editor.deliver_magit_status_result(request, name, output);
    }
    editor
}

#[test]
fn recorded_remote_cases_replay_popup_quit_and_successful_operation() {
    // The rejected-push and no-upstream cases have dedicated tests below.
    for case in recorded().into_iter().filter(|case| case["name"] != "push rejected non-fast-forward" && case["name"] != "remote configured without upstream" && case["name"] != "configured push remote popups") {
        let name = case["name"].as_str().expect("case");
        let snapshots = case["snapshots"].as_array().expect("snapshots");
        let snapshot = |label| snapshots.iter().find(|snapshot| snapshot["label"] == label).expect("label");
        let popup = snapshot("popup");
        let repository = MagitReplayRepo::from_setup_commands(popup["setup_commands"].as_array().expect("setup")).expect("replay repo");
        let mut editor = open_status(&repository);
        let prefix = if name.starts_with("push") { "P" } else if name.starts_with("pull") { "F" } else { "f" };
        key(&mut editor, prefix); wait_popup(&mut editor);
        let (text, faces) = editor.transient_popup().expect("popup");
        assert_eq!(text, popup["transient"]["text"].as_str().expect("popup text"), "{name}");
        assert_faces(&faces, &popup["transient"], &format!("{name}: faces"));
        key(&mut editor, "C-g");
        assert!(editor.transient_popup().is_none(), "{name}: C-g");
        key(&mut editor, prefix); wait_popup(&mut editor); key(&mut editor, "u");
        let running = case["messages"].as_array().expect("messages").iter().filter_map(Value::as_str)
            .find(|message| message.starts_with("Running git ")).expect("running message");
        assert_eq!(editor.echo_message(), running, "{name}: running echo");
        wait(&mut editor);
        assert_eq!(editor.echo_message(), "Git finished", "{name}: finish echo");
        assert_eq!(editor.buffer().contents(), visible(snapshot("finished")), "{name}: refreshed status");
    }
}

#[test]
fn configured_push_remote_popups_replay() {
    let case = recorded().into_iter().find(|case| case["name"] == "configured push remote popups").expect("push remote case");
    let snapshots = case["snapshots"].as_array().expect("snapshots");
    let snapshot = |label| snapshots.iter().find(|snapshot| snapshot["label"] == label).expect("snapshot");
    let repository = MagitReplayRepo::from_setup_commands(snapshot("status")["setup_commands"].as_array().expect("setup")).expect("repo");
    let mut editor = open_status(&repository);
    for (prefix, label) in [("P", "popup"), ("F", "pull-popup"), ("f", "fetch-popup")] {
        key(&mut editor, prefix); wait_popup(&mut editor);
        let (text, faces) = editor.transient_popup().expect("popup"); let expected = snapshot(label);
        assert_eq!(text, expected["transient"]["text"].as_str().expect("text"), "{label}");
        assert_faces(&faces, &expected["transient"], &format!("{label}: faces"));
        key(&mut editor, "C-g");
    }
}

#[test]
fn no_upstream_remote_popups_replay_without_inventing_origin() {
    let case = recorded().into_iter().find(|case| case["name"] == "remote configured without upstream").expect("no-upstream case");
    let snapshots = case["snapshots"].as_array().expect("snapshots");
    let snapshot = |label| snapshots.iter().find(|snapshot| snapshot["label"] == label).expect("snapshot");
    let repository = MagitReplayRepo::from_setup_commands(snapshot("status")["setup_commands"].as_array().expect("setup")).expect("replay repo");
    let mut buffer = Buffer::new(); buffer.set_default_directory(Some(repository.root().to_path_buf()));
    let mut editor = Editor::new(buffer).expect("editor"); editor.set_process_environment(repository.environment());
    editor.run_command_by_name("magit-status").expect("status"); wait(&mut editor);
    for (key_name, label) in [("P", "push-popup"), ("F", "pull-popup"), ("f", "fetch-popup")] {
        key(&mut editor, key_name); wait_popup(&mut editor);
        let (text, faces) = editor.transient_popup().expect("popup");
        let expected = snapshot(label);
        assert_eq!(text, expected["transient"]["text"].as_str().expect("text"), "{label}");
        assert_faces(&faces, &expected["transient"], &format!("{label}: faces"));
        assert_eq!(editor.window_snapshots().len(), expected["windows"].as_array().expect("windows").len(), "{label}: windows");
        key(&mut editor, "C-g");
    }
    assert_eq!(editor.buffer().contents(), visible(snapshot("status")), "status");
}

#[test]
fn rejected_push_replays_error_status_and_process_buffer() {
    let case = recorded().into_iter().find(|case| case["name"] == "push rejected non-fast-forward").expect("rejected case");
    let snapshots = case["snapshots"].as_array().expect("snapshots");
    let failed = snapshots.iter().find(|snapshot| snapshot["label"] == "failed").expect("failed snapshot");
    let repository = MagitReplayRepo::from_setup_commands(failed["setup_commands"].as_array().expect("setup")).expect("replay repo");
    let mut editor = open_status(&repository);
    let status_before = editor.buffer().contents();
    assert!(status_before.contains("unpushed commit"), "fixture begins with the unpushed commit");
    key(&mut editor, "P"); key(&mut editor, "u"); wait(&mut editor);
    let origin = repository.root().parent().expect("fixture root").join("remote-rejected-origin.git");
    assert_eq!(editor.echo_message(), format!("Git error: failed to push some refs to '{}' [Type $ to see #<buffer magit-process: remote-rejected> for details]", origin.display()));
    assert_eq!(editor.buffer().contents(), status_before, "status stays unchanged after rejected push");
    assert!(editor.switch_to_buffer("magit-process: remote-rejected"));
    let root = repository.root().parent().expect("fixture root").display().to_string();
    let expected = non_progress_process_lines(&strip_ansi(failed["process_buffer"].as_str().expect("process buffer"))).replace("<MAGIT-REPOS>", &root);
    assert_eq!(non_progress_process_lines(push_process(&editor.buffer().contents())).trim(), expected.trim(), "process buffer");
}

#[test]
fn upstream_push_uses_the_tracked_merge_ref_not_the_local_branch() {
    use std::process::Command;
    let repo = support::git_repo::GitRepo::new();
    let bare_parent = tempfile::tempdir().expect("bare parent");
    let bare = bare_parent.path().join("origin.git");
    let status = Command::new("git").args(["init", "--bare", bare.to_str().unwrap()]).env_clear().envs(repo.environment()).status().expect("init bare");
    assert!(status.success());
    repo.git(&["remote", "add", "origin", bare.to_str().unwrap()]);
    fs::write(repo.root().join("file"), "one\n").unwrap(); repo.git(&["add", "file"]); repo.git(&["commit", "-m", "initial"]);
    repo.git(&["push", "origin", "main:trunk"]); repo.git(&["branch", "--set-upstream-to=origin/trunk", "main"]);
    fs::write(repo.root().join("file"), "two\n").unwrap(); repo.git(&["add", "file"]); repo.git(&["commit", "-m", "second"]);
    let mut buffer = Buffer::new(); buffer.set_default_directory(Some(repo.root().to_path_buf()));
    let mut editor = Editor::new(buffer).unwrap(); editor.set_process_environment(repo.environment());
    editor.run_command_by_name("magit-status").unwrap(); wait(&mut editor);
    key(&mut editor, "P"); key(&mut editor, "u"); wait(&mut editor);
    let head = repo.git_output(&["rev-parse", "HEAD"]);
    let output = Command::new("git").args(["--git-dir", bare.to_str().unwrap(), "rev-parse", "trunk"]).output().expect("bare trunk");
    assert_eq!(String::from_utf8(output.stdout).unwrap().trim(), head.trim(), "push updated origin/trunk");
    assert!(!Command::new("git").args(["--git-dir", bare.to_str().unwrap(), "show-ref", "--verify", "--quiet", "refs/heads/main"]).status().expect("origin main").success(), "push did not create origin/main");
}

/// Recent commits keep commas inside subjects; only the ref decorations are normalized.
#[test]
fn recent_commits_keep_commas_in_subjects() {
    let repo = support::git_repo::GitRepo::new();
    fs::write(repo.root().join("file"), "one\n").unwrap();
    repo.git(&["add", "file"]);
    repo.git(&["commit", "-m", "fix a, b, and c"]);
    let mut buffer = Buffer::new();
    buffer.set_default_directory(Some(repo.root().to_path_buf()));
    let mut editor = Editor::new(buffer).unwrap();
    editor.set_process_environment(repo.environment());
    editor.run_command_by_name("magit-status").unwrap();
    wait(&mut editor);
    let hash = repo.git_output(&["rev-parse", "--short", "HEAD"]);
    let hash = hash.trim();
    assert!(editor.buffer().contents().contains(&format!("Recent commits\n{hash} main fix a, b, and c\n")), "{}", editor.buffer().contents());
}

fn repo_with_upstream() -> (support::git_repo::GitRepo, tempfile::TempDir, std::path::PathBuf) {
    use std::process::Command;
    let repo = support::git_repo::GitRepo::new();
    let bare_parent = tempfile::tempdir().expect("bare parent");
    let bare = bare_parent.path().join("origin.git");
    assert!(Command::new("git").args(["init", "--bare", bare.to_str().unwrap()]).env_clear().envs(repo.environment()).status().expect("init bare").success());
    repo.git(&["remote", "add", "origin", bare.to_str().unwrap()]);
    fs::write(repo.root().join("file"), "one\n").unwrap(); repo.git(&["add", "file"]); repo.git(&["commit", "-m", "initial"]);
    repo.git(&["push", "-u", "origin", "main"]);
    (repo, bare_parent, bare)
}

fn status_editor(repo: &support::git_repo::GitRepo) -> Editor {
    let mut buffer = Buffer::new(); buffer.set_default_directory(Some(repo.root().to_path_buf()));
    let mut editor = Editor::new(buffer).unwrap(); editor.set_process_environment(repo.environment());
    editor.run_command_by_name("magit-status").unwrap(); wait(&mut editor);
    editor
}

/// The F popup shows the repository's own branch.<name>.rebase, read asynchronously before it opens.
#[test]
fn pull_popup_shows_the_configured_rebase_value() {
    let (repo, _bare_parent, _bare) = repo_with_upstream();
    repo.git(&["config", "branch.main.rebase", "true"]);
    let mut editor = status_editor(&repo);
    key(&mut editor, "F");
    wait_popup(&mut editor);
    let (text, faces) = editor.transient_popup().expect("F popup");
    let line = text.find("branch.main.rebase [").expect("rebase line");
    let chars = |byte: usize| text[..byte].chars().count();
    let true_start = chars(line + "branch.main.rebase [".len());
    let default_start = chars(line + text[line..].find("default:false").expect("default choice"));
    let face_at = |start: usize| faces.iter().find(|run| run.start <= start && start < run.end).map(|run| run.face);
    assert_eq!(face_at(true_start), Some("transient-value"), "true is the active value");
    assert_eq!(face_at(default_start), Some("transient-inactive-value"), "default:false is inactive");
}

/// Keys typed while the popup's context is still loading go to the popup, in order: `P u` typed
/// back to back pushes and never reaches the status buffer as `u` (unstage).
#[test]
fn keys_typed_before_the_popup_opens_go_to_it() {
    use std::process::Command;
    let (repo, _bare_parent, bare) = repo_with_upstream();
    fs::write(repo.root().join("file"), "two\n").unwrap(); repo.git(&["add", "file"]); repo.git(&["commit", "-m", "second"]);
    fs::write(repo.root().join("staged"), "s\n").unwrap(); repo.git(&["add", "staged"]);
    let mut editor = status_editor(&repo);
    key(&mut editor, "P"); key(&mut editor, "u");
    wait(&mut editor); wait(&mut editor);
    let head = repo.git_output(&["rev-parse", "HEAD"]);
    let origin = Command::new("git").args(["--git-dir", bare.to_str().unwrap(), "rev-parse", "main"]).output().expect("origin main");
    assert_eq!(String::from_utf8(origin.stdout).unwrap().trim(), head.trim(), "P u pushed");
    assert_eq!(repo.git_output(&["diff", "--cached", "--name-only"]).trim(), "staged", "nothing was unstaged");
    assert!(editor.transient_popup().is_none());
}

#[test]
fn push_remote_defaults_and_unset_never_fall_back_to_upstream() {
    use std::process::Command;
    let (repo, _bare_parent, origin) = repo_with_upstream();
    repo.git(&["config", "remote.pushDefault", "origin"]);
    fs::write(repo.root().join("file"), "two\n").unwrap(); repo.git(&["add", "file"]); repo.git(&["commit", "-m", "second"]);
    let mut editor = status_editor(&repo);
    key(&mut editor, "P"); wait_popup(&mut editor);
    assert!(editor.transient_popup().expect("P popup").0.contains(" p origin/main\n"));
    key(&mut editor, "p"); wait(&mut editor);
    let head = repo.git_output(&["rev-parse", "HEAD"]);
    let pushed = Command::new("git").args(["--git-dir", origin.to_str().unwrap(), "rev-parse", "main"]).output().expect("origin main");
    assert_eq!(String::from_utf8(pushed.stdout).unwrap().trim(), head.trim());
    repo.git(&["config", "--unset-all", "remote.pushDefault"]);
    let mut editor = status_editor(&repo);
    key(&mut editor, "P"); wait_popup(&mut editor); key(&mut editor, "p");
    assert_eq!(editor.echo_message(), "No push-remote is configured for main");
    assert!(editor.transient_popup().is_none());
}

#[test]
fn branch_push_remote_overrides_push_default() {
    use std::process::Command;
    let (repo, bare_parent, origin) = repo_with_upstream();
    let other = bare_parent.path().join("other.git");
    assert!(Command::new("git").args(["init", "--bare", other.to_str().unwrap()]).env_clear().envs(repo.environment()).status().expect("init other").success());
    repo.git(&["remote", "add", "other", other.to_str().unwrap()]);
    repo.git(&["config", "remote.pushDefault", "origin"]); repo.git(&["config", "branch.main.pushRemote", "other"]);
    fs::write(repo.root().join("file"), "two\n").unwrap(); repo.git(&["add", "file"]); repo.git(&["commit", "-m", "second"]);
    let mut editor = status_editor(&repo); key(&mut editor, "P"); wait_popup(&mut editor); key(&mut editor, "p"); wait(&mut editor);
    let head = repo.git_output(&["rev-parse", "HEAD"]);
    let other_head = Command::new("git").args(["--git-dir", other.to_str().unwrap(), "rev-parse", "main"]).output().expect("other main");
    assert_eq!(String::from_utf8(other_head.stdout).unwrap().trim(), head.trim());
    let origin_head = Command::new("git").args(["--git-dir", origin.to_str().unwrap(), "rev-parse", "main"]).output().expect("origin main");
    assert_ne!(String::from_utf8(origin_head.stdout).unwrap().trim(), head.trim());
}

/// With remote.pushDefault=origin, `f p` fetches origin and `F p` pulls origin's branch
/// (magit-pull-from-pushremote runs `git pull <remote> <branch>`).
#[test]
fn fetch_and_pull_from_the_push_remote() {
    use std::process::Command;
    let (repo, bare_parent, origin) = repo_with_upstream();
    repo.git(&["config", "remote.pushDefault", "origin"]);
    let clone = bare_parent.path().join("clone");
    let git = |directory: &std::path::Path, arguments: &[&str]| {
        assert!(Command::new("git").args(arguments).current_dir(directory).env_clear().envs(repo.environment()).status().expect("clone git").success(), "{arguments:?}");
    };
    git(bare_parent.path(), &["clone", "-b", "main", origin.to_str().unwrap(), clone.to_str().unwrap()]);
    fs::write(clone.join("file"), "remote\n").unwrap();
    git(&clone, &["-c", "user.name=Remote", "-c", "user.email=remote@example.invalid", "commit", "-am", "remote change"]);
    git(&clone, &["push", "origin", "main"]);
    let remote_head = String::from_utf8(Command::new("git").args(["--git-dir", origin.to_str().unwrap(), "rev-parse", "main"]).output().unwrap().stdout).unwrap();
    let mut editor = status_editor(&repo);
    key(&mut editor, "f"); wait_popup(&mut editor); key(&mut editor, "p"); wait(&mut editor); wait(&mut editor);
    assert_eq!(repo.git_output(&["rev-parse", "refs/remotes/origin/main"]).trim(), remote_head.trim(), "f p fetched origin");
    assert_ne!(repo.git_output(&["rev-parse", "HEAD"]).trim(), remote_head.trim(), "fetch did not merge");
    key(&mut editor, "F"); wait_popup(&mut editor); key(&mut editor, "p"); wait(&mut editor); wait(&mut editor);
    assert_eq!(repo.git_output(&["rev-parse", "HEAD"]).trim(), remote_head.trim(), "F p pulled origin main");
    assert_eq!(repo.git_output(&["show", "HEAD:file"]).trim(), "remote");
}

/// C-g while the popup's context loads cancels it: no popup opens when the context arrives.
#[test]
fn quit_while_the_popup_loads_cancels_it() {
    let (repo, _bare_parent, _bare) = repo_with_upstream();
    fs::write(repo.root().join("staged"), "s\n").unwrap(); repo.git(&["add", "staged"]);
    let mut editor = status_editor(&repo);
    key(&mut editor, "P"); key(&mut editor, "C-g");
    wait(&mut editor);
    for _ in 0..20 { editor.poll_processes(); std::thread::sleep(Duration::from_millis(5)); }
    assert!(editor.transient_popup().is_none(), "no popup opens after C-g");
    assert_eq!(repo.git_output(&["rev-list", "--count", "origin/main..HEAD"]).trim(), "0");
}

/// With no upstream, `P u` and `F u` refuse with a message instead of using an invented remote.
#[test]
fn upstream_actions_without_upstream_report_and_touch_nothing() {
    use std::process::Command;
    let repo = support::git_repo::GitRepo::new();
    let bare_parent = tempfile::tempdir().expect("bare parent");
    let bare = bare_parent.path().join("origin.git");
    assert!(Command::new("git").args(["init", "--bare", bare.to_str().unwrap()]).env_clear().envs(repo.environment()).status().expect("init bare").success());
    repo.git(&["remote", "add", "origin", bare.to_str().unwrap()]);
    fs::write(repo.root().join("file"), "one\n").unwrap(); repo.git(&["add", "file"]); repo.git(&["commit", "-m", "initial"]);
    let mut buffer = Buffer::new(); buffer.set_default_directory(Some(repo.root().to_path_buf()));
    let mut editor = Editor::new(buffer).unwrap(); editor.set_process_environment(repo.environment());
    editor.run_command_by_name("magit-status").unwrap(); wait(&mut editor);
    for (prefix, verb) in [("P", "push"), ("F", "pull")] {
        key(&mut editor, prefix); wait_popup(&mut editor); key(&mut editor, "u"); wait(&mut editor);
        assert_eq!(editor.echo_message(), format!("Cannot {verb} main: no upstream is configured"));
        assert!(editor.transient_popup().is_none(), "{prefix} u closed the popup");
    }
    let refs = Command::new("git").args(["--git-dir", bare.to_str().unwrap(), "for-each-ref"]).output().expect("origin refs");
    assert!(refs.stdout.is_empty(), "nothing was pushed: {}", String::from_utf8_lossy(&refs.stdout));
}
