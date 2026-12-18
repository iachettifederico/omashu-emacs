use std::{fs, thread, time::{Duration, Instant}};
use my_emacs::{buffer::Buffer, editor::Editor, keys::Key};
use tempfile::tempdir;

fn press(editor: &mut Editor, keys: &str) { for key in keys.split_whitespace() { editor.handle_key(key.parse::<Key>().unwrap()); } }
fn org(source: &str) -> (tempfile::TempDir, Editor) {
    let directory = tempdir().unwrap(); let path = directory.path().join("babel.org"); fs::write(&path, source).unwrap();
    (directory, Editor::new(Buffer::open(path).unwrap()).unwrap())
}
fn wait(editor: &mut Editor) {
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline { editor.poll_processes(); if editor.process_live_count() == 0 { return; } thread::sleep(Duration::from_millis(5)); }
    panic!("babel process did not finish: {}", editor.echo_message());
}

#[test]
fn ruby_src_bodies_keep_the_recorded_native_faces() {
    let (_directory, editor) = org("#+begin_src ruby\nputs 'ruby'\n#+end_src\n");
    let spans = editor.buffer().highlights(0, usize::MAX);
    assert!(spans.contains(&(1, 0, 4, "(font-lock-builtin-face org-block)".into())));
    assert!(spans.contains(&(1, 5, 11, "(font-lock-string-face org-block)".into())));
}

#[test]
fn ruby_babel_confirms_then_inserts_and_replaces_value_results() {
    let (_directory, mut editor) = org("#+begin_src ruby :results value\n[1,2].sum\n#+end_src\n");
    editor.goto_char(0).unwrap(); press(&mut editor, "C-c C-c");
    assert!(editor.minibuffer().unwrap().display_prompt.starts_with("Evaluate this ruby code block on your system? "));
    press(&mut editor, "y"); wait(&mut editor);
    assert_eq!(editor.buffer().contents(), "#+begin_src ruby :results value\n[1,2].sum\n#+end_src\n\n#+RESULTS:\n: 3\n");
    editor.goto_char(0).unwrap(); press(&mut editor, "C-c C-c"); press(&mut editor, "y"); wait(&mut editor);
    assert_eq!(editor.buffer().contents(), "#+begin_src ruby :results value\n[1,2].sum\n#+end_src\n\n#+RESULTS:\n: 3\n");
}

#[test]
fn declined_ruby_babel_keeps_text_and_echoes_oracle_message() {
    let (_directory, mut editor) = org("#+begin_src ruby\n1\n#+end_src\n");
    press(&mut editor, "C-c C-c"); press(&mut editor, "n");
    assert_eq!(editor.echo_message(), "Evaluation of this ruby code block is aborted.");
    assert_eq!(editor.buffer().contents(), "#+begin_src ruby\n1\n#+end_src\n");
}
