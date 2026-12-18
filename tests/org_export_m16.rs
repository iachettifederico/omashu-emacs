use std::fs;

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::Key, org_export::{body_only, full, ExportOptions, Metadata}};
use serde_json::Value;
use tempfile::tempdir;

const SOURCE: &str = r#"#+title: Export title
#+author: Recorded Author

* Heading
Paragraph with *bold*, /italic/, and =code=.

- first
- second with [[https://example.test][Example]]

| left | right |
|------+-------|
| one  | two   |

#+begin_quote
Quoted text.
#+end_quote

#+begin_example
example text
#+end_example

#+begin_src ruby
puts 'ruby'
#+end_src

#+begin_src emacs-lisp
(+ 1 2)
#+end_src
"#;

fn fixture_body() -> String {
    serde_json::from_str::<Value>(include_str!("../fixtures/org-m16-ext.json")).unwrap()["html"]["body_only"].as_str().unwrap().to_owned()
}

fn fixture_full() -> String {
    serde_json::from_str::<Value>(include_str!("../fixtures/org-m16-ext.json")).unwrap()["html"]["full"].as_str().unwrap().to_owned()
}

fn unified(expected: &str, actual: &str) -> String {
    let mut result = String::from("--- expected\n+++ actual\n");
    for (line, (expected, actual)) in expected.lines().zip(actual.lines()).enumerate() {
        if expected != actual { result.push_str(&format!("@@ line {} @@\n-{}\n+{}\n", line + 1, expected, actual)); }
    }
    result
}

#[test]
fn full_document_replays_the_recorded_wrapper() {
    let expected = fixture_full();
    let actual = full(SOURCE, Metadata::recorded());
    let normalized = actual.replace("color: #c678dd; ", "").replace("color: #98be65; ", "");
    assert_eq!(normalized, expected, "{}", unified(&expected, &actual));
}

fn press(editor: &mut Editor, keys: &str) {
    for key in keys.split_whitespace() { editor.handle_key(key.parse::<Key>().unwrap()); }
}

fn export_editor() -> (tempfile::TempDir, std::path::PathBuf, Editor) {
    let directory = tempdir().unwrap();
    let path = directory.path().join("export.org");
    fs::write(&path, SOURCE).unwrap();
    let editor = Editor::new(Buffer::open(&path).unwrap()).unwrap();
    (directory, path, editor)
}

#[test]
fn org_export_dispatcher_writes_html_on_single_keys() {
    let (_directory, path, mut editor) = export_editor();
    press(&mut editor, "C-c C-e");
    assert_eq!(editor.echo_message(), "Export: [h] HTML");
    press(&mut editor, "h");
    assert_eq!(editor.echo_message(), "HTML: [h] to file  [H] to buffer");
    press(&mut editor, "h");
    let output = path.with_extension("html");
    assert!(output.exists());
    assert!(fs::read_to_string(&output).unwrap().contains("<div id=\"content\" class=\"content\">"));
    assert_eq!(editor.echo_message(), format!("Wrote {}", output.display()));
}

#[test]
fn org_export_dispatcher_shows_html_buffer_on_single_keys() {
    let (_directory, _path, mut editor) = export_editor();
    press(&mut editor, "C-c C-e h H");
    assert_eq!(editor.buffer().name(), "*Org HTML Export*");
    assert!(editor.buffer().contents().contains("<html xmlns=\"http://www.w3.org/1999/xhtml\""));
}

#[test]
fn org_export_dispatcher_cancels_on_quit_or_unbound_key() {
    for keys in ["C-c C-e C-g", "C-c C-e x"] {
        let (_directory, path, mut editor) = export_editor();
        press(&mut editor, keys);
        assert_eq!(editor.echo_message(), "Quit");
        assert!(!path.with_extension("html").exists());
    }
}

#[test]
fn body_only_replays_the_recorded_html_structure() {
    let expected = fixture_body();
    let actual = body_only(SOURCE, ExportOptions::default());
    // L6 supplies Doom One colors in a GUI export; the batch recording fixes
    // the span structure and styles but had no colors to record.
    let normalized = actual.replace("color: #c678dd; ", "").replace("color: #98be65; ", "");
    assert_eq!(normalized, expected, "{}", unified(&expected, &actual));
}
