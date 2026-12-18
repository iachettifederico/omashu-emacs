use std::{fs, str::FromStr, time::{Duration, Instant}};

use omashu_emacs::{dired::{parse_listing_line, read_directory}, keys::{Key, KeyBase}};

#[test]
fn parses_names_with_spaces_unicode_and_symlink_targets() {
    let spaced = parse_listing_line("-rw-r--r-- 1 user group 6 Jan  2  2026 two words-λ.txt").unwrap();
    assert_eq!(spaced.name, "two words-λ.txt");
    assert_eq!(spaced.target, None);

    let link = parse_listing_line("lrwxrwxrwx 1 user group 9 Jan  2  2026 link name -> target λ.txt").unwrap();
    assert_eq!(link.name, "link name");
    assert_eq!(link.target.as_deref(), Some("target λ.txt"));
}

#[test]
fn lists_ten_thousand_entries_within_generous_bound() {
    let temporary = tempfile::tempdir().unwrap();
    for index in 0..10_000 { fs::write(temporary.path().join(format!("entry-{index:05}")), "").unwrap(); }
    let started = Instant::now();
    let listing = read_directory(temporary.path().to_path_buf(), true).unwrap();
    assert_eq!(listing.entries.len(), 10_002, "ls -a includes . and ..");
    assert!(started.elapsed() < Duration::from_secs(10), "listing took {:?}", started.elapsed());
}

// dired-m7 L8: `omashu-emacs <directory>` opens dired like `emacs <directory>`; the binary uses Editor::dired.
#[test]
fn editor_dired_opens_a_read_only_dired_buffer() {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(directory.path().join("file.txt"), "x").unwrap();
    let mut editor = omashu_emacs::editor::Editor::new(omashu_emacs::buffer::Buffer::new()).unwrap();
    editor.dired(directory.path());
    assert_eq!(editor.buffer().mode_name(), "dired-mode");
    let text = editor.buffer().contents();
    assert!(text.contains("file.txt"), "{text}");
}

#[test]
fn find_file_opens_a_directory_in_dired() {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(directory.path().join("file.txt"), "x").unwrap();
    let mut editor = omashu_emacs::editor::Editor::new(omashu_emacs::buffer::Buffer::new()).unwrap();
    editor.handle_key(Key::from_str("C-x").unwrap());
    editor.handle_key(Key::from_str("C-f").unwrap());
    for character in directory.path().to_string_lossy().chars() { editor.handle_key(Key::named(KeyBase::Char(character))); }
    editor.handle_key(Key::from_str("RET").unwrap());

    assert_eq!(editor.buffer().mode_name(), "dired-mode");
    assert!(editor.buffer().contents().contains("file.txt"));
}

#[test]
fn dired_next_deadline_wakes_for_an_open_dired_auto_revert_check() {
    let directory = tempfile::tempdir().unwrap();
    let mut editor = omashu_emacs::editor::Editor::new(omashu_emacs::buffer::Buffer::new()).unwrap();
    editor.dired(directory.path());

    let deadline = editor.next_deadline().expect("open dired needs an auto-revert wakeup");
    let until_deadline = deadline.saturating_duration_since(Instant::now());
    assert!(until_deadline <= Duration::from_secs(1), "dired wakeup must be at most one second away: {until_deadline:?}");
}

#[test]
fn dired_auto_revert_rereads_changed_directory_without_moving_point() {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(directory.path().join("kept.txt"), "kept\n").unwrap();
    let mut editor = omashu_emacs::editor::Editor::new(omashu_emacs::buffer::Buffer::new()).unwrap();
    editor.dired(directory.path());
    assert!(editor.buffer().line_text(editor.buffer().point().0).unwrap().contains("kept.txt"));

    std::fs::write(directory.path().join("fresh.txt"), "fresh\n").unwrap();
    assert!(editor.tick(Instant::now() + Duration::from_secs(2)));

    let buffer = editor.buffer();
    assert!(buffer.contents().contains("fresh.txt"));
    assert!(buffer.line_text(buffer.point().0).unwrap().contains("kept.txt"));
    assert!(editor.echo_message().is_empty());
}

// dired-m7 L24 (user): "if we're on dired and I hit C-x C-f, it should start looking from the
// directory we have in dired" - a dired buffer's default-directory is the directory it shows.
#[test]
fn commands_in_dired_start_from_the_dired_directory() {
    let root = tempfile::tempdir().unwrap();
    let shown = root.path().join("shown");
    std::fs::create_dir(&shown).unwrap();
    std::fs::write(shown.join("inside.txt"), "x").unwrap();
    let mut editor = omashu_emacs::editor::Editor::new(omashu_emacs::buffer::Buffer::new()).unwrap();
    editor.dired(&shown);

    editor.handle_key("C-x".parse().unwrap());
    editor.handle_key("C-f".parse().unwrap());
    let prompt = editor.minibuffer().expect("find-file prompt").display_prompt;
    assert!(prompt.ends_with(&format!("Find file: {}/", shown.display())), "{prompt}");
    let candidates: Vec<String> = editor.minibuffer().unwrap().candidates.iter().map(|line| line.text.clone()).collect();
    assert!(candidates.contains(&"inside.txt".to_owned()), "{candidates:?}");
    editor.handle_key("C-g".parse().unwrap());

    editor.handle_key("H-G".parse().unwrap()); // ripgrep the current directory
    let prompt = editor.minibuffer().expect("ripgrep prompt").display_prompt;
    assert!(prompt.contains("shown"), "{prompt}");
    editor.handle_key("C-g".parse().unwrap());
}
