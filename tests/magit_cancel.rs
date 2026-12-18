mod support;

use std::{fs, str::FromStr, thread, time::{Duration, Instant}};

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::Key};
use support::git_repo::GitRepo;

fn key(editor: &mut Editor, notation: &str) {
    editor.handle_key(Key::from_str(notation).expect("test key"));
}

fn wait_for(editor: &mut Editor, condition: impl Fn(&Editor) -> bool, what: &str) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        editor.poll_processes();
        if condition(editor) { return; }
        thread::sleep(Duration::from_millis(5));
    }
    panic!("{what}: {}", editor.echo_message());
}

fn wait_for_status(editor: &mut Editor) {
    wait_for(editor, |editor| editor.git_live_count() == 0 && editor.buffer().contents().starts_with("Head:"), "status did not finish");
}

fn wait_for_popup(editor: &mut Editor) {
    wait_for(editor, |editor| editor.transient_popup().is_some(), "Magit transient did not open");
}

fn wait_for_minibuffer(editor: &mut Editor) {
    wait_for(editor, |editor| editor.minibuffer().is_some(), "Magit prompt did not open");
}

fn process_buffers(editor: &mut Editor) -> Vec<(String, String)> {
    let selected = editor.buffer().name().to_owned();
    let mut buffers = Vec::new();
    for name in editor.buffer_names().into_iter().filter(|name| name.starts_with("magit-process: ")) {
        assert!(editor.switch_to_buffer(&name), "process buffer remains selectable");
        buffers.push((name, editor.buffer().contents().to_owned()));
    }
    assert!(editor.switch_to_buffer(&selected), "restore selected buffer");
    buffers.sort();
    buffers
}

#[derive(Debug, PartialEq, Eq)]
struct GitState {
    head: String,
    branch: String,
    index: String,
    tracked: String,
    stash: String,
    gitignore: String,
    exclude: String,
}

fn state(repository: &GitRepo) -> GitState {
    GitState {
        head: repository.git_output(&["rev-parse", "HEAD"]),
        branch: repository.git_output(&["branch", "--show-current"]),
        index: repository.git_output(&["write-tree"]),
        tracked: fs::read_to_string(repository.root().join("tracked.txt")).expect("read worktree file"),
        stash: repository.git_output(&["stash", "list", "--format=%H%x00%gs"]),
        gitignore: fs::read_to_string(repository.root().join(".gitignore")).expect("read gitignore"),
        exclude: fs::read_to_string(repository.root().join(".git/info/exclude")).expect("read exclude"),
    }
}

fn fixture() -> (GitRepo, Editor) {
    let repository = GitRepo::new();
    fs::write(repository.root().join("tracked.txt"), "base\n").expect("write tracked file");
    fs::write(repository.root().join(".gitignore"), "*.keep\n").expect("write gitignore");
    repository.git(&["add", "tracked.txt", ".gitignore"]);
    repository.git(&["commit", "-m", "initial"]);
    repository.git(&["init", "--bare", "../origin.git"]);
    repository.git(&["remote", "add", "origin", "../origin.git"]);
    repository.git(&["push", "-u", "origin", "main"]);
    repository.git(&["branch", "feature"]);
    repository.git(&["checkout", "feature"]);
    repository.git(&["checkout", "main"]);
    fs::write(repository.root().join("tracked.txt"), "stash payload\n").expect("write stash payload");
    repository.git(&["stash", "push", "-m", "saved"]);
    fs::write(repository.root().join(".git/info/exclude"), "*.private\n").expect("write exclude");
    fs::write(repository.root().join("tracked.txt"), "staged\n").expect("write staged change");
    repository.git(&["add", "tracked.txt"]);
    fs::write(repository.root().join("tracked.txt"), "unstaged\n").expect("write unstaged change");
    fs::write(repository.root().join("generated.tmp"), "untracked\n").expect("write untracked file");

    let mut buffer = Buffer::new();
    buffer.set_default_directory(Some(repository.root().to_path_buf()));
    let mut editor = Editor::new(buffer).expect("editor");
    editor.set_process_environment(repository.environment());
    key(&mut editor, "C-c"); key(&mut editor, "g"); wait_for_status(&mut editor);
    (repository, editor)
}

fn cancel_prompt(repository: &GitRepo, editor: &mut Editor, label: &str) {
    let before = state(repository);
    let process_before = process_buffers(editor);
    key(editor, "C-g");
    assert_eq!(editor.git_live_count(), 0, "{label}: cancellation queues no Git mutation");
    assert!(editor.minibuffer().is_none(), "{label}: cancellation closes the minibuffer");
    assert_eq!(editor.echo_message(), "Quit", "{label}: cancellation reports Emacs quit");
    // Give any accidentally queued process an opportunity to start and publish output.
    for _ in 0..10 { editor.poll_processes(); thread::sleep(Duration::from_millis(5)); }
    assert_eq!(editor.git_live_count(), 0, "{label}: cancellation leaves no Git mutation live");
    assert_eq!(state(repository), before, "{label}: cancellation preserves every repository surface");
    assert_eq!(process_buffers(editor), process_before, "{label}: cancellation appends nothing to magit-process");
}

fn open_transient(editor: &mut Editor, prefix: &str, suffix: &str) {
    key(editor, prefix);
    wait_for_popup(editor);
    key(editor, suffix);
}

fn cancel_selector(repository: &GitRepo, editor: &mut Editor) {
    let before = state(repository);
    let process_before = process_buffers(editor);
    key(editor, "C-g");
    assert_eq!(editor.git_live_count(), 0, "r i selector: cancellation queues no Git mutation");
    assert!(editor.buffer().name().starts_with("magit: "), "r i selector: cancellation restores Magit status");
    assert_eq!(editor.echo_message(), "Quit", "r i selector: cancellation reports Emacs quit");
    assert_eq!(state(repository), before, "r i selector: cancellation preserves every repository surface");
    assert_eq!(process_buffers(editor), process_before, "r i selector: cancellation appends nothing to magit-process");
}

#[test]
fn c_g_cancels_every_magit_prompt_without_queuing_a_mutation() {
    // b b
    { let (repository, mut editor) = fixture(); open_transient(&mut editor, "b", "b"); wait_for_minibuffer(&mut editor); cancel_prompt(&repository, &mut editor, "b b checkout"); }
    // b c, at both the Ivy start-point and plain branch-name prompts.
    { let (repository, mut editor) = fixture(); open_transient(&mut editor, "b", "c"); wait_for_minibuffer(&mut editor); cancel_prompt(&repository, &mut editor, "b c start point"); }
    { let (repository, mut editor) = fixture(); open_transient(&mut editor, "b", "c"); wait_for_minibuffer(&mut editor); key(&mut editor, "RET"); wait_for_minibuffer(&mut editor); cancel_prompt(&repository, &mut editor, "b c branch name"); }
    // b s / b S
    for suffix in ["s", "S"] { let (repository, mut editor) = fixture(); open_transient(&mut editor, "b", suffix); wait_for_minibuffer(&mut editor); cancel_prompt(&repository, &mut editor, &format!("b {suffix} spin branch name")); }
    // z z / z p
    { let (repository, mut editor) = fixture(); open_transient(&mut editor, "z", "z"); wait_for_minibuffer(&mut editor); cancel_prompt(&repository, &mut editor, "z z stash message"); }
    { let (repository, mut editor) = fixture(); open_transient(&mut editor, "z", "p"); wait_for_minibuffer(&mut editor); cancel_prompt(&repository, &mut editor, "z p stash selection"); }
    // r e and r i's commit selector.
    { let (repository, mut editor) = fixture(); open_transient(&mut editor, "r", "e"); wait_for_minibuffer(&mut editor); cancel_prompt(&repository, &mut editor, "r e rebase target"); }
    { let (repository, mut editor) = fixture(); open_transient(&mut editor, "r", "i"); wait_for(&mut editor, |editor| editor.buffer().name().starts_with("magit-log-select: "), "r i selector did not open"); cancel_selector(&repository, &mut editor); }
    // V V / V v
    for suffix in ["V", "v"] { let (repository, mut editor) = fixture(); open_transient(&mut editor, "V", suffix); wait_for_minibuffer(&mut editor); cancel_prompt(&repository, &mut editor, &format!("V {suffix} revert selection")); }
    // i t / i p
    for suffix in ["t", "p"] { let (repository, mut editor) = fixture(); open_transient(&mut editor, "i", suffix); wait_for_minibuffer(&mut editor); cancel_prompt(&repository, &mut editor, &format!("i {suffix} ignore rule")); }
}
