use std::{fs, time::{Duration, Instant}};

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::{Key, KeyBase}};
use tempfile::tempdir;

fn key(notation: &str) -> Key { notation.parse().unwrap() }
fn type_text(editor: &mut Editor, text: &str) { for character in text.chars() { editor.handle_key(Key::named(KeyBase::Char(character))); } }

fn poll_until(editor: &mut Editor, predicate: impl Fn(&Editor) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        editor.poll_processes();
        if predicate(editor) { return; }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("ripgrep did not finish: {:?}", editor.minibuffer());
}

#[test]
fn project_ripgrep_replays_recorded_candidates_and_opens_line() {
    let temporary = tempdir().unwrap();
    let root = temporary.path().join("consult-project");
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("README.md"), "project readme\n").unwrap();
    fs::write(root.join("src/alpha.txt"), "alpha needle\n").unwrap();
    fs::write(root.join("src/beta.txt"), "beta needle\n").unwrap();
    fs::create_dir(root.join(".git")).unwrap();
    let mut editor = Editor::new(Buffer::open(root.join("README.md")).unwrap()).unwrap();

    editor.handle_key(key("H-g"));
    assert!(editor.minibuffer().unwrap().display_prompt.ends_with("Ripgrep (Project consult-project): #"));
    type_text(&mut editor, "needle");
    poll_until(&mut editor, |editor| editor.process_live_count() == 0 && editor.minibuffer().unwrap().candidates.len() == 2);
    assert_eq!(editor.minibuffer().unwrap().candidates.iter().map(|line| line.text.as_str()).collect::<Vec<_>>(), ["src/alpha.txt:1:alpha needle", "src/beta.txt:1:beta needle"]);
    editor.handle_key(key("RET"));
    assert_eq!(editor.buffer().contents(), "alpha needle\n");
}

#[test]
fn project_ripgrep_sorts_same_file_matches_by_numeric_line_number() {
    let temporary = tempdir().unwrap();
    let root = temporary.path().join("repo");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir(root.join(".git")).unwrap();
    let file = root.join("matches.txt");
    fs::write(&file, format!("{}needle at line ten\nneedle at line eleven\n", "no match\n".repeat(9))).unwrap();
    let mut editor = Editor::new(Buffer::open(file).unwrap()).unwrap();

    editor.handle_key(key("H-g"));
    type_text(&mut editor, "needle");
    poll_until(&mut editor, |editor| editor.process_live_count() == 0 && editor.minibuffer().unwrap().candidates.len() == 2);
    assert_eq!(editor.minibuffer().unwrap().candidates.iter().map(|line| line.text.as_str()).collect::<Vec<_>>(), ["matches.txt:10:needle at line ten", "matches.txt:11:needle at line eleven"]);
}

#[test]
fn debounce_starts_at_its_deadline_without_another_event() {
    let temporary = tempdir().unwrap();
    let root = temporary.path().join("repo");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir(root.join(".git")).unwrap();
    let file = root.join("file.txt");
    fs::write(&file, "needle\n").unwrap();
    let mut editor = Editor::new(Buffer::open(file).unwrap()).unwrap();

    editor.handle_key(key("H-g"));
    type_text(&mut editor, "needle");
    let deadline = editor.next_deadline().expect("debounced search deadline");
    std::thread::sleep(deadline.saturating_duration_since(Instant::now()) + Duration::from_millis(20));
    assert!(editor.tick(Instant::now()), "deadline starts the search");
    poll_until(&mut editor, |editor| editor.process_live_count() == 0 && !editor.minibuffer().unwrap().candidates.is_empty());
}

#[test]
fn reopening_ripgrep_discards_queued_output_from_the_previous_session() {
    let temporary = tempdir().unwrap();
    let root = temporary.path().join("repo");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir(root.join(".git")).unwrap();
    let file = root.join("file.txt");
    fs::write(&file, format!("old-only\n{}", "old-only\n".repeat(20_000))).unwrap();
    let mut editor = Editor::new(Buffer::open(&file).unwrap()).unwrap();

    editor.handle_key(key("H-g"));
    type_text(&mut editor, "old");
    std::thread::sleep(Duration::from_millis(250));
    editor.tick(Instant::now());
    std::thread::sleep(Duration::from_millis(20));
    editor.handle_key(key("C-g"));
    fs::write(&file, "new-only\n").unwrap();
    editor.handle_key(key("H-g"));
    type_text(&mut editor, "new");
    poll_until(&mut editor, |editor| editor.process_live_count() == 0 && !editor.minibuffer().unwrap().candidates.is_empty());
    assert!(editor.minibuffer().unwrap().candidates.iter().all(|candidate| candidate.text.contains("new-only")));
}

#[test]
fn newer_query_discards_stale_results_and_quit_reaps() {
    let temporary = tempdir().unwrap();
    let root = temporary.path().join("repo");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir(root.join(".git")).unwrap();
    fs::write(root.join("file.txt"), format!("abc-only\n{}", "abcd-new\n".repeat(20_000))).unwrap();
    let mut editor = Editor::new(Buffer::open(root.join("file.txt")).unwrap()).unwrap();

    editor.handle_key(key("H-g"));
    type_text(&mut editor, "abc");
    poll_until(&mut editor, |editor| editor.process_live_count() <= 1);
    type_text(&mut editor, "d");
    poll_until(&mut editor, |editor| editor.process_live_count() == 0 && !editor.minibuffer().unwrap().candidates.is_empty());
    let candidates = editor.minibuffer().unwrap().candidates;
    assert!(candidates.iter().all(|candidate| candidate.text.contains("abcd-new")));
    editor.handle_key(key("C-g"));
    assert_eq!(editor.process_live_count(), 0);
}
