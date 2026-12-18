use std::fs;

use omashu_emacs::{
    buffer::Buffer,
    dired::{format_free_space, read_directory},
    editor::Editor,
    icons::{icon_for_directory, DiredIcon},
};

#[test]
fn free_space_format_matches_emacs_31_file_size_human_readable() {
    // Emacs 31.1: (file-size-human-readable BYTES 'iec " " "B")
    for (bytes, expected) in [
        (0, "0 B"),
        (1023, "1023 B"),
        (1024, "1 KiB"),
        (1_610_612_736, "1.5 GiB"),
        (21_474_836_480, "20 GiB"),
        (1_099_511_627_776, "1 TiB"),
    ] {
        assert_eq!(format_free_space(bytes), expected, "{bytes} bytes");
    }
}

#[test]
fn free_space_and_hidden_hints_are_display_only_in_emacs_header_order() {
    let directory = tempfile::tempdir().unwrap();
    fs::write(directory.path().join(".hidden"), "").unwrap();
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.dired(directory.path());

    let hint = editor.dired_header_hint().expect("free-space header hint");
    assert!(hint.starts_with(" ("), "{hint}");
    assert!(hint.contains(" available) (1 hidden — . to show)"), "{hint}");
    assert!(!editor.buffer().contents().contains("available"));
}

#[test]
fn directory_icons_match_nerd_icons_name_and_kind_rules_once_per_listing() {
    // Recorded with nerd-icons 20260117.1631: `nerd-icons-icon-for-dir` receives full paths.
    let root = tempfile::tempdir().unwrap();
    let downloads = root.path().join("Downloads");
    let repository = root.path().join("repository");
    let plain = root.path().join("plain");
    let linked = root.path().join("linked");
    fs::create_dir(&downloads).unwrap();
    fs::create_dir(&repository).unwrap();
    fs::create_dir(repository.join(".git")).unwrap();
    fs::create_dir(&plain).unwrap();
    std::os::unix::fs::symlink(&plain, &linked).unwrap();

    assert_eq!(icon_for_directory(&downloads), DiredIcon::Downloads);
    assert_eq!(icon_for_directory(&repository), DiredIcon::GitRepository);
    assert_eq!(icon_for_directory(&plain), DiredIcon::Directory);
    assert_eq!(icon_for_directory(&linked), DiredIcon::DirectorySymlink);

    let listing = read_directory(root.path().to_path_buf(), true).unwrap();
    let decorations = listing.visible_line_decorations();
    for (name, expected) in [
        ("Downloads", '\u{f024d}'),
        ("repository", '\u{f0401}'),
        ("plain", '\u{e6ad}'),
        ("linked", '\u{e0ed}'),
    ] {
        let entry_index = listing.entries.iter().filter(|entry| entry.name != ".").position(|entry| entry.name == name).unwrap();
        let decoration = decorations[entry_index + 1].as_ref().unwrap();
        assert_eq!(omashu_emacs::icons::icon_for(decoration.icon, name), Some(expected));
    }
}
