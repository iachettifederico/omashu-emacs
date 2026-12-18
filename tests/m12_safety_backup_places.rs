use std::{fs, path::Path};

use omashu_emacs::{backup, save_place::{self, Place}};

fn contents(directory: &Path) -> Vec<(String, Vec<u8>)> {
    let mut files = fs::read_dir(directory).unwrap().map(|entry| {
        let path = entry.unwrap().path();
        (path.file_name().unwrap().to_string_lossy().into_owned(), fs::read(&path).unwrap())
    }).collect::<Vec<_>>();
    files.sort();
    files
}

#[test]
fn backups_with_bangs_keep_their_own_numbered_history() {
    let root = tempfile::tempdir().unwrap();
    let backups = tempfile::tempdir().unwrap();
    let paths = [root.path().join("!important"), root.path().join("dir/!x"), root.path().join("ends!")];
    fs::create_dir_all(paths[1].parent().unwrap()).unwrap();

    for path in paths {
        fs::write(&path, "first").unwrap();
        backup::create(&path, backups.path()).unwrap();
        fs::write(&path, "second").unwrap();
        backup::create(&path, backups.path()).unwrap();
        let stem = path.display().to_string().replace('!', "!!").replace('/', "!");
        assert_eq!(contents(backups.path()).into_iter().filter(|(name, _)| name.starts_with(&format!("{stem}.~"))).map(|(_, bytes)| String::from_utf8(bytes).unwrap()).collect::<Vec<_>>(), ["first", "second"], "{}", path.display());
    }
}

#[test]
fn backup_pruning_does_not_cross_escaped_path_stems() {
    let root = tempfile::tempdir().unwrap();
    let backups = tempfile::tempdir().unwrap();
    let bang = root.path().join("a!b");
    let slash = root.path().join("a/b");
    fs::create_dir_all(slash.parent().unwrap()).unwrap();
    fs::write(&bang, "bang-0").unwrap();
    fs::write(&slash, "slash-0").unwrap();

    for version in 1..=3 {
        backup::create(&bang, backups.path()).unwrap();
        fs::write(&bang, format!("bang-{version}")).unwrap();
    }
    let bang_backups = contents(backups.path()).into_iter().filter(|(_, bytes)| bytes.starts_with(b"bang-")).collect::<Vec<_>>();

    for version in 1..=7 {
        backup::create(&slash, backups.path()).unwrap();
        fs::write(&slash, format!("slash-{version}")).unwrap();
    }

    assert_eq!(contents(backups.path()).into_iter().filter(|(_, bytes)| bytes.starts_with(b"bang-")).collect::<Vec<_>>(), bang_backups);
}

#[cfg(unix)]
#[test]
fn fallback_backup_replaces_a_destination_symlink_without_following_it() {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let source = root.path().join("source");
    let unrelated = root.path().join("unrelated");
    fs::write(&source, "backup bytes").unwrap();
    fs::write(&unrelated, "do not truncate").unwrap();
    fs::write(data.path().join("backup-files"), "not a directory").unwrap();
    std::os::unix::fs::symlink(&unrelated, backup::fallback_path(&data.path().join("backup-files"))).unwrap();

    assert!(!backup::create_or_fallback(&source, &data.path().join("backup-files")).unwrap());
    assert_eq!(fs::read_to_string(&unrelated).unwrap(), "do not truncate");
    assert_eq!(fs::read_to_string(data.path().join("%backup%~")).unwrap(), "backup bytes");
}

#[test]
fn save_place_round_trips_tabs_and_newlines_and_loads_legacy_entries() {
    let data = tempfile::tempdir().unwrap();
    let path = data.path().join("tab\tand\nnewline.txt");
    fs::write(&path, "x").unwrap();
    let places = data.path().join("places");
    let mut entries = Vec::new();
    save_place::record(&mut entries, &path, 1);
    save_place::write(&places, &mut entries);

    assert_eq!(save_place::load(&places), vec![Place::File { path, position: 1 }]);
    fs::write(&places, "3\t/legacy.txt\nnot a place\n").unwrap();
    assert_eq!(save_place::load(&places), vec![Place::File { path: "/legacy.txt".into(), position: 3 }]);
}

#[test]
fn save_place_load_stops_at_the_entry_limit() {
    let data = tempfile::tempdir().unwrap();
    let places = data.path().join("places");
    let contents = (0..=save_place::LIMIT).map(|number| format!("{number}\t/{number}\n")).collect::<String>();
    fs::write(&places, contents).unwrap();
    let loaded = save_place::load(&places);
    assert_eq!(loaded.len(), save_place::LIMIT);
    assert_eq!(loaded.last(), Some(&Place::File { path: "/399".into(), position: 399 }));
}
