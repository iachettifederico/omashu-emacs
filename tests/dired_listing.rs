use std::{fs, time::{Duration, Instant}};

use my_emacs::dired::{parse_listing_line, read_directory};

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

// dired-m7 L8: `my-emacs <directory>` opens dired like `emacs <directory>`; the binary uses Editor::dired.
#[test]
fn editor_dired_opens_a_read_only_dired_buffer() {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(directory.path().join("file.txt"), "x").unwrap();
    let mut editor = my_emacs::editor::Editor::new(my_emacs::buffer::Buffer::new()).unwrap();
    editor.dired(directory.path());
    assert_eq!(editor.buffer().mode_name(), "dired-mode");
    let text = editor.buffer().contents();
    assert!(text.contains("file.txt"), "{text}");
}
