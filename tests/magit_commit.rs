mod support;

use my_emacs::{buffer::Buffer, editor::Editor, keys::Key};
use std::{
    str::FromStr,
    thread,
    time::{Duration, Instant},
};
use support::git_repo::GitRepo;

fn editor_at(repo: &GitRepo) -> Editor {
    repo.git(&["config", "user.name", "Test Author"]);
    repo.git(&["config", "user.email", "test@example.invalid"]);
    let mut buffer = Buffer::new();
    buffer.set_default_directory(Some(repo.root().to_path_buf()));
    let mut editor = Editor::new(buffer).unwrap();
    editor.run_command_by_name("magit-status").unwrap();
    wait(&mut editor);
    editor
}
fn key(editor: &mut Editor, notation: &str) {
    editor.handle_key(Key::from_str(notation).unwrap());
}
fn wait(editor: &mut Editor) {
    let until = Instant::now() + Duration::from_secs(3);
    while Instant::now() < until {
        editor.poll_processes();
        if editor.git_live_count() == 0 {
            return;
        }
        thread::sleep(Duration::from_millis(5));
    }
    panic!("git work did not finish");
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

#[test]
fn commit_cancel_never_creates_a_commit() {
    let repo = staged_repo();
    let before = repo.git_output(&["rev-parse", "HEAD"]);
    let mut editor = editor_at(&repo);
    key(&mut editor, "c");
    key(&mut editor, "c");
    key(&mut editor, "x");
    key(&mut editor, "C-c");
    key(&mut editor, "C-k");
    wait(&mut editor);
    assert_eq!(repo.git_output(&["rev-parse", "HEAD"]), before);
}

#[test]
fn commit_finishes_asynchronously_and_refreshes_status() {
    let repo = staged_repo();
    let mut editor = editor_at(&repo);
    key(&mut editor, "c");
    key(&mut editor, "c");
    for character in "message".chars() {
        key(&mut editor, &character.to_string());
    }
    key(&mut editor, "C-c");
    key(&mut editor, "C-c");
    wait(&mut editor);
    wait(&mut editor);
    assert_eq!(
        repo.git_output(&["log", "-1", "--format=%s"]).trim(),
        "message",
        "{}",
        editor.echo_message()
    );
    assert!(editor.buffer().contents().contains("Head:"));
}
