#[path = "support/git_repo.rs"]
mod git_repo;

use std::{fs, thread, time::{Duration, Instant}};

use git_repo::GitRepo;
use my_emacs::git::{GitCommand, GitCommandKind, GitManager};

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

#[test]
fn workflow_reserves_mutation_slot_until_the_editor_finishes_it() {
    let repo = GitRepo::new();
    fs::write(repo.root().join("later"), "preserve me\n").unwrap();
    let mut manager = GitManager::new();

    // This delayed first phase models `stash create`; `add` is a user mutation
    // arriving before the editor can schedule the workflow's next phase.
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
