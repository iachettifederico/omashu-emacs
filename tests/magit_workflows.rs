#[path = "support/git_repo.rs"]
mod git_repo;

use std::{fs, str::FromStr, thread, time::{Duration, Instant}};

use git_repo::GitRepo;
use omashu_emacs::{buffer::Buffer, editor::Editor, git::{GitCommand, GitCommandKind, GitManager}, keys::Key};

fn command(repo: &GitRepo, arguments: &[&str]) -> GitCommand {
    GitCommand::new(repo.root(), arguments.iter().map(ToString::to_string).collect(), GitCommandKind::Mutation)
        .with_environment(repo.environment())
}

fn poll_until(manager: &mut GitManager, count: usize) {
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut completed = 0;
    while Instant::now() < deadline {
        manager.poll(|_| completed += 1);
        if completed == count { return; }
        thread::sleep(Duration::from_millis(5));
    }
    panic!("git commands did not finish");
}

fn key(editor: &mut Editor, notation: &str) { editor.handle_key(Key::from_str(notation).unwrap()); }

fn open_status(repository: &GitRepo) -> Editor {
    let mut buffer = Buffer::new();
    buffer.set_default_directory(Some(repository.root().to_path_buf()));
    let mut editor = Editor::new(buffer).unwrap();
    editor.set_process_environment(repository.environment());
    key(&mut editor, "C-c"); key(&mut editor, "g");
    wait_for(&mut editor, |editor| editor.git_live_count() == 0 && editor.buffer().contents().starts_with("Head:"));
    editor
}

fn wait_for(editor: &mut Editor, done: impl Fn(&Editor) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        editor.poll_processes();
        if done(editor) { return; }
        thread::sleep(Duration::from_millis(2));
    }
    panic!("editor did not finish: {}", editor.echo_message());
}

fn wait_for_prompt(editor: &mut Editor) { wait_for(editor, |editor| editor.minibuffer().is_some()); }
fn wait_for_popup(editor: &mut Editor) { wait_for(editor, |editor| editor.transient_popup().is_some()); }
fn finish(editor: &mut Editor) { wait_for(editor, |editor| editor.git_live_count() == 0 && (editor.echo_message() == "Git finished" || editor.echo_message() == "Staying on HEAD due to uncommitted changes")); }

fn workflow_repo() -> GitRepo {
    let repo = GitRepo::new();
    fs::write(repo.root().join("tracked.txt"), "base\n").unwrap();
    repo.git(&["add", "tracked.txt"]); repo.git(&["commit", "-m", "initial"]);
    repo
}

fn process_log(editor: &mut Editor) -> String {
    assert!(editor.switch_to_buffer("magit-process: repository"));
    editor.buffer().contents().to_owned()
}

#[test]
fn workflow_reserves_mutation_slot_until_the_editor_finishes_it() {
    let repo = GitRepo::new();
    fs::write(repo.root().join("later"), "preserve me\n").unwrap();
    let mut manager = GitManager::new();
    manager.begin_workflow(command(&repo, &["-c", "alias.delay=!sleep 0.1", "delay"]), 41).unwrap();
    manager.run(command(&repo, &["add", "later"])).unwrap();
    assert_eq!(manager.begin_workflow(command(&repo, &["status", "--short"]), 42), Err("Git is busy".into()));
    poll_until(&mut manager, 1);
    thread::sleep(Duration::from_millis(50));
    manager.poll(|completion| panic!("mutation escaped workflow lock: {completion:?}"));
    assert_eq!(repo.git_output(&["diff", "--cached", "--name-only"]), "");
    manager.finish_workflow(repo.root(), 41);
    poll_until(&mut manager, 1);
    assert_eq!(repo.git_output(&["diff", "--cached", "--name-only"]), "later\n");
}

#[test]
fn stash_queues_stage_until_its_snapshot_and_reset_finish() {
    let repo = workflow_repo();
    fs::write(repo.root().join("tracked.txt"), "pre-stash\n").unwrap();
    let mut editor = open_status(&repo);
    editor.goto_magit_section("file", "tracked.txt").unwrap();
    key(&mut editor, "z"); wait_for_popup(&mut editor); key(&mut editor, "z"); wait_for_prompt(&mut editor);
    for key_name in ["s", "a", "v", "e", "RET"] { key(&mut editor, key_name); }
    // Issue a normal status mutation before polling the stash's create completion.
    key(&mut editor, "s");
    finish(&mut editor);
    let log = process_log(&mut editor);
    let create = log.find("stash create").unwrap();
    let store = log.find("stash store").unwrap();
    let reset = log.find("reset --hard -q").unwrap();
    let add = log.rfind("add -- tracked.txt").unwrap();
    assert!(create < store && store < reset && reset < add, "stage interleaved with stash workflow:\n{log}");
    assert_eq!(repo.git_output(&["show", "stash@{0}:tracked.txt"]), "pre-stash\n");
    assert_eq!(repo.git_output(&["show", ":tracked.txt"]), "base\n");
    assert_eq!(fs::read_to_string(repo.root().join("tracked.txt")).unwrap(), "base\n");
}

#[test]
fn spin_out_queues_stage_until_the_ref_move_finishes() {
    let repo = workflow_repo();
    let remote = repo.root().parent().unwrap().join("origin.git");
    repo.git(&["init", "--bare", remote.to_str().unwrap()]);
    repo.git(&["remote", "add", "origin", remote.to_str().unwrap()]); repo.git(&["push", "-u", "origin", "main"]);
    fs::write(repo.root().join("unpushed.txt"), "unpushed\n").unwrap();
    repo.git(&["add", "unpushed.txt"]); repo.git(&["commit", "-m", "unpushed"]);
    fs::write(repo.root().join("later.txt"), "stage-after-spin\n").unwrap();
    let mut editor = open_status(&repo);
    editor.goto_magit_section("file", "later.txt").unwrap();
    key(&mut editor, "b"); wait_for_popup(&mut editor); key(&mut editor, "S"); wait_for_prompt(&mut editor);
    for key_name in ["s", "p", "u", "n", "RET"] { key(&mut editor, key_name); }
    key(&mut editor, "s");
    finish(&mut editor);
    let log = process_log(&mut editor);
    let reset = log.find("reset --hard").unwrap_or_else(|| panic!("spin-out did not reset source:\n{log}"));
    let add = log.rfind("add -- later.txt").unwrap_or_else(|| panic!("stage command missing:\n{log}"));
    assert!(reset < add, "stage interleaved with spin-out:\n{log}");
    assert_eq!(repo.git_output(&["branch", "--show-current"]), "main\n");
    assert_eq!(repo.git_output(&["rev-parse", "main"]), repo.git_output(&["rev-parse", "origin/main"]));
    assert_eq!(repo.git_output(&["show", ":later.txt"]), "stage-after-spin\n");
    // A lock serializes editor Git mutations only.  An external filesystem write between
    // the dirty check and reset is outside this guarantee, as it is in synchronous Magit.
}

#[test]
fn failed_spin_releases_the_workflow_lock_and_preserves_the_repository() {
    let repo = workflow_repo();
    let remote = repo.root().parent().unwrap().join("origin.git");
    repo.git(&["init", "--bare", remote.to_str().unwrap()]);
    repo.git(&["remote", "add", "origin", remote.to_str().unwrap()]);
    repo.git(&["push", "origin", "main"]);
    let unrelated = GitRepo::new();
    fs::write(unrelated.root().join("unrelated.txt"), "unrelated\n").unwrap();
    unrelated.git(&["add", "unrelated.txt"]); unrelated.git(&["commit", "-m", "unrelated"]);
    unrelated.git(&["remote", "add", "origin", remote.to_str().unwrap()]);
    unrelated.git(&["push", "origin", "HEAD:other"]);
    repo.git(&["fetch", "origin"]);
    repo.git(&["branch", "--set-upstream-to=origin/other", "main"]);
    fs::write(repo.root().join("later.txt"), "stage after failure\n").unwrap();

    let mut editor = open_status(&repo);
    editor.goto_magit_section("file", "later.txt").unwrap();
    key(&mut editor, "b"); wait_for_popup(&mut editor); key(&mut editor, "S"); wait_for_prompt(&mut editor);
    for key_name in ["f", "a", "i", "l", "e", "d", "RET"] { key(&mut editor, key_name); }
    wait_for(&mut editor, |editor| editor.git_live_count() == 0 && editor.echo_message().starts_with("Git error:"));
    assert_eq!(repo.git_output(&["branch", "--show-current"]), "main\n");
    assert_eq!(repo.git_output(&["branch", "--list", "failed"]), "");
    key(&mut editor, "s");
    wait_for(&mut editor, |_| repo.git_output(&["diff", "--cached", "--name-only"]) == "later.txt\n");
    assert_eq!(repo.git_output(&["show", ":later.txt"]), "stage after failure\n", "the failure must release the workflow lock");
}

#[test]
fn overlapping_stashes_do_not_destroy_the_running_session() {
    let repo = workflow_repo();
    fs::write(repo.root().join("tracked.txt"), "saved\n").unwrap();
    let mut editor = open_status(&repo);
    key(&mut editor, "z"); wait_for_popup(&mut editor); key(&mut editor, "z"); wait_for_prompt(&mut editor); key(&mut editor, "RET");
    // No process completion is polled between these invocations: begin_workflow has
    // synchronously acquired the first operation's lock before the second prompt runs.
    key(&mut editor, "z"); wait_for_popup(&mut editor); key(&mut editor, "z"); wait_for_prompt(&mut editor); key(&mut editor, "RET");
    assert_eq!(editor.echo_message(), "Git is busy", "second stash must not replace the first session");
    finish(&mut editor);
    assert_eq!(repo.git_output(&["show", "stash@{0}:tracked.txt"]), "saved\n");
}
