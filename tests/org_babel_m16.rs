use std::{ffi::OsString, fs, path::Path, thread, time::{Duration, Instant}};
use omashu_emacs::{buffer::Buffer, editor::Editor, keys::Key};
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
fn confirm(editor: &mut Editor, prompt: &str) { assert!(editor.minibuffer().unwrap().display_prompt.starts_with(prompt)); press(editor, "y"); }
fn make_executable(path: &Path) { #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap(); } }

#[test]
fn ruby_src_bodies_keep_the_recorded_native_faces() {
    let (_directory, editor) = org("#+begin_src ruby\nputs 'ruby'\n#+end_src\n");
    let spans = editor.buffer().highlights(0, usize::MAX);
    assert!(spans.contains(&(1, 0, 4, "(font-lock-builtin-face org-block)".into())));
    assert!(spans.contains(&(1, 5, 11, "(font-lock-string-face org-block)".into())));
}

#[test]
fn replay_ruby_value_output_and_silent_results() {
    for (source, expected, echo) in [
        ("#+begin_src ruby :results value\n[1,2].sum\n#+end_src\n", "#+begin_src ruby :results value\n[1,2].sum\n#+end_src\n\n#+RESULTS:\n: 3\n", None),
        ("#+begin_src ruby :results output\nputs 'only output'\n#+end_src\n", "#+begin_src ruby :results output\nputs 'only output'\n#+end_src\n\n#+RESULTS:\n: only output\n", None),
        ("#+begin_src ruby :results silent\n[1,2].sum\n#+end_src\n", "#+begin_src ruby :results silent\n[1,2].sum\n#+end_src\n", Some("3")),
    ] {
        let (_directory, mut editor) = org(source); press(&mut editor, "C-c C-c"); confirm(&mut editor, "Evaluate this ruby code block on your system? "); wait(&mut editor);
        assert_eq!(editor.buffer().contents(), expected); if let Some(echo) = echo { assert_eq!(editor.echo_message(), echo); }
    }
}

#[test]
fn ruby_value_results_replace_in_one_undoable_edit() {
    let source = "#+begin_src ruby :results value\n[1,2].sum\n#+end_src\n\n#+RESULTS:\n: 2\n"; let (_directory, mut editor) = org(source);
    press(&mut editor, "C-c C-c"); confirm(&mut editor, "Evaluate this ruby code block on your system? "); wait(&mut editor);
    assert_eq!(editor.buffer().contents(), "#+begin_src ruby :results value\n[1,2].sum\n#+end_src\n\n#+RESULTS:\n: 3\n"); press(&mut editor, "C-/");
    assert_eq!(editor.buffer().contents(), source);
}

#[test]
fn declined_ruby_babel_keeps_text_and_echoes_oracle_message() {
    let (_directory, mut editor) = org("#+begin_src ruby\n1\n#+end_src\n");
    press(&mut editor, "C-c C-c"); assert!(editor.minibuffer().unwrap().display_prompt.starts_with("Evaluate this ruby code block on your system? ")); press(&mut editor, "n");
    assert_eq!(editor.echo_message(), "Evaluation of this ruby code block is aborted."); assert_eq!(editor.buffer().contents(), "#+begin_src ruby\n1\n#+end_src\n");
}

#[test]
fn replay_emacs_lisp_value_output_and_silent_results() {
    for (source, expected, echo) in [
        ("#+begin_src emacs-lisp :results value\n(+ 1 2)\n#+end_src\n", "#+begin_src emacs-lisp :results value\n(+ 1 2)\n#+end_src\n\n#+RESULTS:\n: 3\n", None),
        ("#+begin_src emacs-lisp :results output\n(princ \"output\\n\")\n#+end_src\n", "#+begin_src emacs-lisp :results output\n(princ \"output\\n\")\n#+end_src\n\n#+RESULTS:\n: output\n", None),
        ("#+begin_src emacs-lisp :results silent\n(+ 4 5)\n#+end_src\n", "#+begin_src emacs-lisp :results silent\n(+ 4 5)\n#+end_src\n", Some("9")),
    ] {
        let (_directory, mut editor) = org(source); press(&mut editor, "C-c C-c"); confirm(&mut editor, "Evaluate this emacs-lisp code block on your system? ");
        assert_eq!(editor.buffer().contents(), expected); if let Some(echo) = echo { assert_eq!(editor.echo_message(), echo); }
    }
}

#[test]
fn unsupported_emacs_lisp_is_a_documented_no_runtime_divergence() {
    // Divergence from Emacs: no Emacs runtime is embedded, so unsupported forms become a result.
    let (_directory, mut editor) = org("#+begin_src emacs-lisp\n(message \"x\")\n#+end_src\n"); press(&mut editor, "C-c C-c"); confirm(&mut editor, "Evaluate this emacs-lisp code block on your system? ");
    assert_eq!(editor.buffer().contents(), "#+begin_src emacs-lisp\n(message \"x\")\n#+end_src\n\n#+RESULTS:\n: elisp-subset: unsupported form (message \"x\")\n");
}

#[test]
fn org_blocks_are_confirmed_then_echo_the_raw_silent_body() {
    let source = "#+begin_src org :results value\n* generated\n#+end_src\n"; let (_directory, mut editor) = org(source); press(&mut editor, "C-c C-c"); confirm(&mut editor, "Evaluate this org code block on your system? ");
    assert_eq!(editor.buffer().contents(), source); assert_eq!(editor.echo_message(), "* generated");
}

#[test]
fn replay_mermaid_argv_result_and_missing_file_error() {
    let (directory, mut editor) = org("#+begin_src mermaid :file diagram.png\ngraph TD; A-->B;\n#+end_src\n"); let bin = directory.path().join("bin"); fs::create_dir(&bin).unwrap(); let command = bin.join("mmdc"); fs::copy("tests/support/fake_mmdc", &command).unwrap(); make_executable(&command); let log = directory.path().join("mmdc.log");
    editor.set_process_environment(vec![(OsString::from("PATH"), OsString::from(bin)), (OsString::from("FAKE_MMDC_LOG"), OsString::from(&log))]); press(&mut editor, "C-c C-c"); assert!(editor.minibuffer().is_none()); wait(&mut editor);
    assert_eq!(editor.buffer().contents(), "#+begin_src mermaid :file diagram.png\ngraph TD; A-->B;\n#+end_src\n\n#+RESULTS:\n[[file:diagram.png]]\n"); let argv = fs::read_to_string(&log).unwrap().lines().skip(1).map(str::to_owned).collect::<Vec<_>>(); assert_eq!(argv[0], "-i"); assert_eq!(argv[2], "-o"); assert_eq!(argv[3], directory.path().join("diagram.png").to_string_lossy()); assert!(argv[1].starts_with(std::env::temp_dir().to_string_lossy().as_ref())); assert!(directory.path().join("diagram.png").exists());
    let (_directory, mut editor) = org("#+begin_src mermaid\ngraph TD; A-->B;\n#+end_src\n"); press(&mut editor, "C-c C-c"); assert_eq!(editor.echo_message(), "mermaid requires a \":file\" header argument");
}

#[test]
fn missing_mermaid_cli_keeps_text_and_explains_installation() {
    let (_directory, mut editor) = org("#+begin_src mermaid :file diagram.png\ngraph TD; A-->B;\n#+end_src\n"); editor.set_process_environment(vec![(OsString::from("PATH"), OsString::from(""))]); press(&mut editor, "C-c C-c");
    assert_eq!(editor.echo_message(), "mmdc not found; install mermaid-cli"); assert_eq!(editor.buffer().contents(), "#+begin_src mermaid :file diagram.png\ngraph TD; A-->B;\n#+end_src\n");
}

/// ob-mermaid's temporary input file is deleted once mmdc finishes, so runs never accumulate in the temp directory.
#[test]
fn mermaid_input_file_is_removed_after_the_run() {
    let (directory, mut editor) = org("#+begin_src mermaid :file diagram.png\ngraph TD; A-->B;\n#+end_src\n");
    let bin = directory.path().join("bin"); fs::create_dir(&bin).unwrap(); let command = bin.join("mmdc"); fs::copy("tests/support/fake_mmdc", &command).unwrap(); make_executable(&command);
    let log = directory.path().join("mmdc.log");
    editor.set_process_environment(vec![(OsString::from("PATH"), OsString::from(&bin)), (OsString::from("FAKE_MMDC_LOG"), OsString::from(&log))]);
    press(&mut editor, "C-c C-c"); wait(&mut editor);
    let argv = fs::read_to_string(&log).unwrap(); let args = argv.lines().collect::<Vec<_>>();
    let input = args.iter().position(|arg| *arg == "-i").map(|index| args[index + 1]).expect("mmdc received -i");
    assert!(!Path::new(input).exists(), "mermaid input {input} was left behind");
}
