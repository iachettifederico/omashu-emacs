#[path = "support/git_repo.rs"]
mod git_repo;

use std::{fs, thread, time::{Duration, Instant}};

use git_repo::GitRepo;
use omashu_emacs::{buffer::Buffer, editor::Editor, git::{GitCommand, GitCommandKind, GitManager}};

fn poll_until(manager: &mut GitManager, count: usize) -> Vec<omashu_emacs::git::GitCompletion> {
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut completed = Vec::new();
    while Instant::now() < deadline {
        manager.poll(|completion| completed.push(completion));
        if completed.len() == count { return completed; }
        thread::sleep(Duration::from_millis(5));
    }
    panic!("git commands did not finish: {completed:?}");
}

fn command(repo: &GitRepo, arguments: &[&str], kind: GitCommandKind) -> GitCommand {
    GitCommand::new(repo.root(), arguments.iter().map(ToString::to_string).collect(), kind).with_environment(repo.environment())
}

fn poll_editor_until(editor: &mut Editor) {
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        if editor.poll_processes() { return; }
        thread::sleep(Duration::from_millis(5));
    }
    panic!("editor did not receive git completion");
}

#[test]
fn async_command_returns_immediately_and_delivers_unicode_output_via_polling() {
    let repo = GitRepo::new();
    let mut manager = GitManager::new();
    let started = Instant::now();
    manager.run(command(&repo, &["-c", "alias.delay=!sleep 0.1; printf 'héllö\\n'", "delay"], GitCommandKind::Read)).unwrap();
    assert!(started.elapsed() < Duration::from_millis(50), "run waited for git");
    let completed = poll_until(&mut manager, 1);
    assert_eq!(completed[0].stdout, "héllö\n");
    assert_eq!(completed[0].status, 0);
}

#[test]
fn failure_is_logged_in_magit_process_format_and_reported_to_echo_area() {
    let repo = GitRepo::new();
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.run_git(command(&repo, &["rev-parse", "--verify", "missing"], GitCommandKind::Read)).unwrap();
    poll_editor_until(&mut editor);
    assert_eq!(editor.echo_message(), "Git error: Needed a single revision [Type $ to see #<buffer magit-process: repository> for details]");
    assert!(editor.switch_to_buffer("magit-process: repository"));
    assert_eq!(editor.buffer().contents(), "\n128 git … rev-parse --verify missing\nfatal: Needed a single revision\n");
}

#[test]
fn mutations_are_serialized_per_repository_while_reads_can_run() {
    let repo = GitRepo::new();
    fs::write(repo.root().join("one"), "one\n").unwrap();
    fs::write(repo.root().join("two"), "two\n").unwrap();
    let mut manager = GitManager::new();
    manager.run(command(&repo, &["add", "one"], GitCommandKind::Mutation)).unwrap();
    manager.run(command(&repo, &["add", "two"], GitCommandKind::Mutation)).unwrap();
    let completed = poll_until(&mut manager, 2);
    assert_eq!(completed.iter().map(|completion| completion.arguments.as_slice()).collect::<Vec<_>>(), [ ["add".to_owned(), "one".to_owned()].as_slice(), ["add".to_owned(), "two".to_owned()].as_slice() ]);
    assert_eq!(std::process::Command::new("git").args(["diff", "--cached", "--name-only"]).current_dir(repo.root()).output().unwrap().stdout, b"one\ntwo\n");
}

#[test]
fn refresh_requests_coalesce_to_one_pending_request() {
    let repo = GitRepo::new();
    let mut manager = GitManager::new();
    manager.run(command(&repo, &["-c", "alias.delay=!sleep 0.1", "delay"], GitCommandKind::Refresh)).unwrap();
    manager.run(command(&repo, &["status", "--short"], GitCommandKind::Refresh)).unwrap();
    manager.run(command(&repo, &["status", "--short"], GitCommandKind::Refresh)).unwrap();
    let completed = poll_until(&mut manager, 2);
    assert_eq!(completed.len(), 2);
    assert_eq!(completed[1].arguments, ["status", "--short"]);
}

#[test]
fn discovery_reports_magit_not_a_repository_message() {
    let temporary = tempfile::tempdir().unwrap();
    let mut manager = GitManager::new();
    manager.discover(temporary.path(), Vec::new()).unwrap();
    let completed = poll_until(&mut manager, 1);
    assert_eq!(completed[0].repository, None);
    assert_eq!(completed[0].echo_message(), "Not inside a Git repository");
}
