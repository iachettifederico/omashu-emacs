//! L14 finding 7: a directory named like an option ("-rf") is listed, not passed as ls options.
//! Own test binary: it changes the process working directory.

#[test]
fn directory_named_like_an_option_is_listed() {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir(root.path().join("-rf")).unwrap();
    std::fs::write(root.path().join("-rf/inside.txt"), "x").unwrap();
    std::env::set_current_dir(root.path()).unwrap();
    let listing = omashu_emacs::dired::read_directory(std::path::PathBuf::from("-rf"), true).expect("listing succeeds");
    assert!(listing.entries.iter().any(|entry| entry.name == "inside.txt"), "{:?}", listing.entries.iter().map(|e| &e.name).collect::<Vec<_>>());
}
