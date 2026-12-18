use omashu_emacs::icons::{icon_for, DiredIcon};

#[test]
fn nerd_icons_dired_choices_are_recorded_for_fixture_kinds() {
    // Recorded from nerd-icons-dired 20251106.1840, whose configured functions
    // delegate directories to `nerd-icons-icon-for-dir` and files to
    // `nerd-icons-icon-for-file`.
    assert_eq!(icon_for(DiredIcon::Directory, "dir"), Some('\u{e6ad}'));
    assert_eq!(icon_for(DiredIcon::Regular, "a.txt"), Some('\u{f15c}'));
    assert_eq!(icon_for(DiredIcon::Regular, "a.rb"), Some('\u{eb48}'));
    assert_eq!(icon_for(DiredIcon::Regular, "a.rs"), Some('\u{e7a8}'));
    assert_eq!(icon_for(DiredIcon::Regular, "a.sh"), Some('\u{e795}'));
    assert_eq!(icon_for(DiredIcon::Symlink, "link"), Some('\u{f016}'));
    assert_eq!(icon_for(DiredIcon::Regular, "unknown.xyz"), Some('\u{f016}'));
}
