use std::{fs, process::Command};

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::Key};
use tempfile::tempdir;

fn key(notation: &str) -> Key { notation.parse().expect("static key") }

fn fixture_project() -> (tempfile::TempDir, std::path::PathBuf) {
    let temporary = tempdir().expect("temporary project");
    let root = temporary.path().join("consult-project");
    fs::create_dir_all(root.join("nested/deep")).expect("nested fixture directory");
    fs::create_dir_all(root.join("src")).expect("source fixture directory");
    for (path, contents) in [
        (".gitignore", "ignored.txt\n"),
        ("README.md", "project readme\n"),
        ("nested/deep/gamma.txt", "gamma needle\n"),
        ("src/alpha.txt", "alpha needle\n"),
        ("src/beta.txt", "beta needle\n"),
        ("untracked.txt", "untracked needle\n"),
        ("ignored.txt", "ignored needle\n"),
    ] {
        fs::write(root.join(path), contents).expect("fixture file");
    }
    for arguments in [["init", "-q"].as_slice(), ["add", ".gitignore", "README.md", "src", "nested"].as_slice()] {
        let status = Command::new("git").args(arguments).current_dir(&root).status().expect("run git");
        assert!(status.success(), "git {arguments:?}");
    }
    (temporary, root)
}

#[test]
fn project_find_file_replays_recorded_listing_and_opens_selection() {
    let (_temporary, root) = fixture_project();
    let mut editor = Editor::new(Buffer::open(root.join("README.md")).expect("open fixture file")).expect("editor");

    editor.handle_key(key("H-f"));
    let view = editor.minibuffer().expect("project completion");
    assert!(view.display_prompt.ends_with(&format!("Find file in {}/: ", root.display())));
    assert_eq!(view.candidates.iter().map(|line| line.text.as_str()).collect::<Vec<_>>(), ["README.md", ".gitignore", "src/beta.txt", "src/alpha.txt", "untracked.txt", "nested/deep/gamma.txt"]); // M14 L8: vertico-sort-history-length-alpha (fixtures/consult.json)
    assert!(view.candidates[0].selected);

    for character in "src/alpha".chars() { editor.handle_key(Key::named(omashu_emacs::keys::KeyBase::Char(character))); }
    editor.handle_key(key("RET"));
    assert_eq!(editor.buffer().contents(), "alpha needle\n");
}

#[test]
fn consult_line_previews_selection_and_quit_restores_point() {
    let mut buffer = Buffer::new();
    buffer.insert_str("one\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nnine\nten\n");
    buffer.set_point(0).expect("point at buffer start");
    buffer.forward_line(5);
    let original = buffer.point_char_index();
    let mut editor = Editor::new(buffer).expect("editor");

    editor.handle_key(key("C-s"));
    let view = editor.minibuffer().expect("line completion");
    assert!(view.display_prompt.ends_with("Go to line: "));
    assert_eq!(view.candidates.iter().map(|line| line.text.as_str()).collect::<Vec<_>>(), ["six", "seven", "eight", "nine", "ten", "one", "two", "three", "four", "five"]);
    assert!(view.candidates[0].selected);
    editor.handle_key(key("C-n"));
    assert_eq!(editor.buffer().point().0, 6, "selection change previews seven");
    editor.handle_key(key("C-g"));
    assert_eq!(editor.buffer().point_char_index(), original, "quit restores the starting point");
}

#[test]
fn project_root_is_shared_by_nested_files() {
    let (_temporary, root) = fixture_project();
    assert_eq!(omashu_emacs::project::root_from_directory(&root.join("nested/deep")), Some(root));
}

#[test]
fn consult_line_handles_empty_single_and_last_line_wrap() {
    let mut empty = Editor::new(Buffer::new()).expect("editor");
    empty.handle_key(key("C-s"));
    assert_eq!(empty.minibuffer().expect("completion").candidates.len(), 1);

    let mut one = Buffer::new();
    one.insert_str("only");
    let mut one = Editor::new(one).expect("editor");
    one.handle_key(key("C-s"));
    assert_eq!(one.minibuffer().expect("completion").candidates[0].text, "only");

    let mut wrapped = Buffer::new();
    wrapped.insert_str("first\nlast");
    wrapped.set_point(6).expect("last line");
    let mut wrapped = Editor::new(wrapped).expect("editor");
    wrapped.handle_key(key("C-s"));
    assert_eq!(wrapped.minibuffer().expect("completion").candidates.iter().map(|line| line.text.as_str()).collect::<Vec<_>>(), ["last", "first"]);
}

#[test]
fn project_find_file_reports_no_project() {
    let temporary = tempdir().expect("temporary directory");
    let path = temporary.path().join("orphan.txt");
    fs::write(&path, "orphan\n").expect("orphan file");
    let mut editor = Editor::new(Buffer::open(path).expect("open orphan")).expect("editor");

    editor.handle_key(key("H-f"));
    assert_eq!(editor.echo_message(), "No project found");
}

// Parent review (navigation-m6 L5): the listing waited for git to exit before reading its output.
// git blocks once the pipe buffer (~64 KB) is full, so big projects always timed out.
#[test]
fn project_files_lists_projects_larger_than_a_pipe_buffer() {
    let root = tempfile::tempdir().unwrap();
    std::process::Command::new("git").arg("init").arg("-q").current_dir(root.path()).status().unwrap();
    let directory = root.path().join("a/rather/long/directory/name/to/fill/the/pipe");
    std::fs::create_dir_all(&directory).unwrap();
    for index in 0..3000 {
        std::fs::write(directory.join(format!("file_number_{index:05}.rb")), "").unwrap();
    }
    let files = omashu_emacs::project::files(root.path()).expect("large listings must not time out");
    assert_eq!(files.len(), 3000);
    assert!(files.iter().map(|file| file.len() + 1).sum::<usize>() > 64 * 1024, "listing exceeds a pipe buffer");
}
