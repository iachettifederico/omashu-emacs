use omashu_emacs::{dired::{face_ranges, read_directory, EntryKind}, theme::Theme};

#[test]
fn visible_dired_decorations_classify_entries_and_detail_faces() {
    let directory = tempfile::tempdir().unwrap();
    std::fs::create_dir(directory.path().join("dir")).unwrap();
    std::fs::write(directory.path().join("plain.txt"), "").unwrap();
    std::fs::write(directory.path().join("run.sh"), "#!/bin/sh\n").unwrap();
    let mut permissions = std::fs::metadata(directory.path().join("run.sh")).unwrap().permissions();
    #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; permissions.set_mode(0o755); }
    std::fs::set_permissions(directory.path().join("run.sh"), permissions).unwrap();
    std::os::unix::fs::symlink("plain.txt", directory.path().join("link")).unwrap();

    let mut listing = read_directory(directory.path().to_path_buf(), false).unwrap();
    let decorations = listing.visible_line_decorations();
    assert!(decorations.iter().flatten().any(|item| item.kind == EntryKind::Directory));
    assert!(decorations.iter().flatten().any(|item| item.kind == EntryKind::Regular));
    assert!(decorations.iter().flatten().any(|item| item.kind == EntryKind::Executable));
    assert!(decorations.iter().flatten().any(|item| item.kind == EntryKind::Symlink));
    listing.entries.iter_mut().find(|entry| entry.name == "plain.txt").unwrap().mark = '*';
    listing.entries.iter_mut().find(|entry| entry.name == "link").unwrap().mark = 'D';
    let marked = listing.visible_line_decorations().into_iter().flatten().find(|item| item.mark == '*').unwrap();
    let deleted = listing.visible_line_decorations().into_iter().flatten().find(|item| item.mark == 'D').unwrap();
    assert!(face_ranges(&marked).iter().any(|(_, face)| *face == "diredfl-flag-mark"));
    assert!(face_ranges(&deleted).iter().any(|(_, face)| *face == "diredfl-deletion"));

    listing.set_details_shown(true);
    let detailed_rows = listing.visible_line_decorations();
    assert!(detailed_rows.first().unwrap().is_none(), "header has no entry decoration");
    for kind in [EntryKind::Directory, EntryKind::Regular, EntryKind::Executable, EntryKind::Symlink] {
        assert!(detailed_rows.iter().flatten().any(|item| item.kind == kind && item.details.is_some()), "{kind:?} details");
    }
    let detailed = detailed_rows.into_iter().flatten().find(|item| item.kind == EntryKind::Executable).unwrap();
    let ranges = face_ranges(&detailed);
    assert!(ranges.iter().any(|(_, face)| *face == "diredfl-read-priv"));
    assert!(ranges.iter().any(|(_, face)| *face == "diredfl-exec-priv"));
    assert!(ranges.iter().any(|(_, face)| *face == "diredfl-number"));
    assert!(ranges.iter().any(|(_, face)| *face == "diredfl-date-time"));
    assert!(detailed.details.as_ref().unwrap().permissions.start < detailed.details.as_ref().unwrap().size.start);

    let theme = Theme::load();
    for (face, color) in [("diredfl-dir-name", "#66d9ef"), ("diredfl-file-name", "#f8f8f2"), ("diredfl-symlink", "#fd971f"), ("diredfl-exec-priv", "#a6e22e")] {
        assert_eq!(theme.face(face).foreground.hex(), color, "{face}");
    }
    assert!(theme.face("diredfl-symlink").italic);
}

#[test]
fn decoration_name_ranges_match_each_materialized_dired_form() {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(directory.path().join("alpha.txt"), "").unwrap();
    let mut listing = read_directory(directory.path().to_path_buf(), false).unwrap();

    let hidden = listing.visible_line_decorations().into_iter().flatten()
        .find(|decoration| decoration.kind == EntryKind::Regular).unwrap();
    assert_eq!(hidden.name, 2..11, "hidden details line is `  alpha.txt`");

    listing.set_details_shown(true);
    let shown = listing.visible_line_decorations().into_iter().flatten()
        .find(|decoration| decoration.kind == EntryKind::Regular).unwrap();
    assert!(shown.name.start > 2, "shown details retain their ls columns");
    assert_eq!(shown.name.end - shown.name.start, "alpha.txt".chars().count());
}
