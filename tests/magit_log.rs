mod support;
#[path = "support/magit_faces.rs"]
mod magit_faces;

use std::{fs, process::Command, str::FromStr, thread, time::{Duration, Instant}};
use magit_faces::without_l38_hunk_body_faces;

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::Key, magit::RevisionData};
use serde_json::Value;
use support::git_repo::MagitReplayRepo;

fn recorded_log() -> Value {
    serde_json::from_str::<Vec<Value>>(
        &fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/magit-log.json"))
            .expect("read Magit log recording"),
    )
    .expect("parse Magit log recording")
    .into_iter()
    .find(|case| case["name"] == "log opens revision and returns to status")
    .expect("recorded log case")
}

fn revision_data(diff: String) -> RevisionData {
    RevisionData {
        headers: "0123456789012345678901234567890123456789\x1fTest Author <test@example.invalid>\x1fSat Feb 3 04:05:06 2001 +0000\x1fTest Author <test@example.invalid>\x1fSat Feb 3 04:05:06 2001 +0000\x1fsubject\n".into(),
        contained: "* main\n".into(),
        diff,
        stat_width: 0,
    }
}

fn recorded_graph_log() -> Value {
    serde_json::from_str::<Vec<Value>>(
        &fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/magit-log.json"))
            .expect("read Magit log recording"),
    )
    .expect("parse Magit log recording")
    .into_iter()
    .find(|case| case["name"] == "log graph shows every ref")
    .expect("recorded graph log case")
}

fn key(editor: &mut Editor, notation: &str) {
    editor.handle_key(Key::from_str(notation).expect("recorded key"));
}

fn wait_for_status(editor: &mut Editor) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        editor.poll_processes();
        if editor.git_live_count() == 0 && editor.buffer().contents().starts_with("Head:") { return; }
        thread::sleep(Duration::from_millis(5));
    }
    panic!("status did not finish: {}", editor.echo_message());
}

fn wait_for_log(editor: &mut Editor) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        editor.poll_processes();
        if editor.git_live_count() == 0 && editor.buffer().name().starts_with("magit-log: ") { return; }
        thread::sleep(Duration::from_millis(5));
    }
    panic!("log did not finish: {}", editor.echo_message());
}

fn wait_for_revision(editor: &mut Editor) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        editor.poll_processes();
        if editor.git_live_count() == 0 && editor.buffer().name().starts_with("magit-revision: ") { return; }
        thread::sleep(Duration::from_millis(5));
    }
    panic!("revision did not finish: {}", editor.echo_message());
}

fn assert_snapshot(editor: &Editor, snapshot: &Value) {
    assert_eq!(editor.buffer().contents(), snapshot["contents"].as_str().expect("contents"));
    let windows = snapshot["windows"].as_array().expect("windows");
    let actual_windows = editor.window_snapshots();
    assert_eq!(actual_windows.len(), windows.len());
    for (actual, expected) in actual_windows.iter().zip(windows) {
        assert_eq!(actual.buffer, expected["buffer"].as_str().expect("window buffer"));
        let expected_edges = expected["edges"].as_array().expect("edges").iter().map(|edge| edge.as_u64().unwrap() as usize).collect::<Vec<_>>();
        assert_eq!(actual.edges, [expected_edges[0], expected_edges[1], expected_edges[2], expected_edges[3]]);
        assert_eq!(actual.selected, expected["selected"].as_bool().expect("selected"));
        assert_eq!(actual.point, expected["point"].as_u64().expect("point") as usize);
    }
    let selected_point = windows.iter().find(|window| window["selected"].as_bool() == Some(true))
        .and_then(|window| window["point"].as_u64()).expect("selected window point") as usize;
    assert_eq!(editor.buffer().point_char_index(), selected_point.saturating_sub(1));
    assert_eq!(editor.magit_section_at_point(), Some((snapshot["section"]["type"].as_str().unwrap().into(), snapshot["section"]["value"].as_str().unwrap().into())));
    let expected_faces: Vec<(usize, usize, String)> = snapshot["buffer_faces"]["faces"].as_array().expect("faces").iter().map(|face| {
        (face[0].as_u64().unwrap() as usize, face[1].as_u64().unwrap() as usize, face[2].as_str().unwrap().to_owned())
    }).collect();
    let actual_faces = editor.magit_buffer_faces();
    let actual_faces = if editor.buffer().name().starts_with("magit: ") {
        // L38
        without_l38_hunk_body_faces(actual_faces, snapshot["contents"].as_str().expect("status contents"))
    } else { actual_faces };
    assert_eq!(actual_faces, expected_faces);
}

#[test]
fn recorded_log_snapshot_replays_exactly() {
    let case = recorded_log();
    let snapshot = case["snapshots"].as_array().expect("snapshots").iter()
        .find(|snapshot| snapshot["label"] == "log").expect("log snapshot");
    let repository = MagitReplayRepo::from_setup_commands(snapshot["setup_commands"].as_array().expect("setup"))
        .expect("replay repository");
    let mut buffer = Buffer::new();
    buffer.set_default_directory(Some(repository.root().to_path_buf()));
    let mut editor = Editor::new(buffer).expect("editor");
    editor.set_process_environment(repository.environment());

    for notation in ["C-c", "g"] { key(&mut editor, notation); }
    wait_for_status(&mut editor);
    // Preserve the expanded status file and its group-heading point across the
    // log and revision session, as the recorded full-frame status does.
    for notation in ["n", "TAB", "p"] { key(&mut editor, notation); }
    key(&mut editor, "l");
    key(&mut editor, "l");
    wait_for_log(&mut editor);

    assert_eq!(editor.buffer().name(), format!("magit-log: {}", repository.root().file_name().unwrap().to_string_lossy()));
    assert_snapshot(&editor, snapshot);

    let revision = case["snapshots"].as_array().expect("snapshots").iter()
        .find(|snapshot| snapshot["label"] == "revision").expect("revision snapshot");
    key(&mut editor, "n");
    key(&mut editor, "n");
    key(&mut editor, "RET");
    wait_for_revision(&mut editor);
    assert_snapshot(&editor, revision);

    let log_restored = case["snapshots"].as_array().expect("snapshots").iter()
        .find(|snapshot| snapshot["label"] == "log-restored").expect("log-restored snapshot");
    key(&mut editor, "q");
    assert_snapshot(&editor, log_restored);

    let status_restored = case["snapshots"].as_array().expect("snapshots").iter()
        .find(|snapshot| snapshot["label"] == "status-restored").expect("status-restored snapshot");
    key(&mut editor, "q");
    assert_snapshot(&editor, status_restored);
}

#[test]
fn revision_diffstat_preserves_git_computed_columns_for_long_names() {
    // `magit-diff-wash-diffstat` preserves Git's matched `file sep count`
    // fields after decoding instead of assigning a name width.  This is the
    // stat layout Git supplied at this width: the long name makes its shorter
    // sibling's separator wider than the previous fixture's 26-column width.
    let diff = format!(" {:<46} | 1 +\n {:<46} | 1 +\n 2 files changed, 2 insertions(+)\n\ndiff --git short.txt short.txt\nnew file mode 100644\n--- /dev/null\n+++ short.txt\n@@ -0,0 +1 @@\n+short\n", "short.txt", "a-filename-longer-than-twenty-six.txt");
    let mut data = revision_data(diff);
    data.stat_width = 100;
    let (mut document, _) = data.document();
    assert!(document.render().contains(&format!("2 files changed, 2 insertions(+)\n{:<46} | 1 +\n{:<46} | 1 +\n\n", "short.txt", "a-filename-longer-than-twenty-six.txt")));
}

#[test]
fn deletion_and_addition_diff_headings_use_their_non_null_side() {
    let diff = "diff --git a/deleted.txt b/deleted.txt\ndeleted file mode 100644\nindex 1111111..0000000\n--- a/deleted.txt\n+++ /dev/null\n@@ -1 +0,0 @@\n-old\n\ndiff --git a/added.txt b/added.txt\nnew file mode 100644\nindex 0000000..2222222\n--- /dev/null\n+++ b/added.txt\n@@ -0,0 +1 @@\n+new\n".to_owned();
    let (mut document, _) = revision_data(diff).document();
    let rendered = document.render();
    assert!(rendered.contains("deleted   deleted.txt\n"), "deletion heading must use a/: {rendered}");
    assert!(rendered.contains("new file   added.txt\n"), "addition heading must use b/: {rendered}");
    assert!(!rendered.contains("/dev/null"), "null marker is not a Magit file path: {rendered}");
}

#[test]
fn diffstat_at_120_columns_preserves_gits_window_sized_layout() {
    // `magit-diff-use-window-width-as-stat-width` passes 120 to Git
    // (magit-diff.el:2623-2626).  Git supplies a 66-column filename field:
    // 120 - 54 columns for " | ", count, and graph.  `magit-diff-wash-diffstat`
    // (2670-2693) only adds text properties, so this padding is retained.
    let diff = format!(" {:<66} | 1 +\n 1 file changed, 1 insertion(+)\n\n", "long-filename-for-a-wide-window.txt");
    let mut data = revision_data(diff);
    data.stat_width = 120;
    let (mut document, _) = data.document();
    assert!(document.render().contains(&format!("{:<66} | 1 +\n", "long-filename-for-a-wide-window.txt")), "renderer must retain Git's 120-column diffstat field");
}

#[test]
fn revision_decodes_quoted_file_headings_with_shared_diff_helpers() {
    let diff = r#"1 file changed, 1 insertion(+)

diff --git "a \"b\".txt" "a \"b\".txt"
new file mode 100644
index 0000000..587be6b
--- /dev/null
+++ "a \"b\".txt"
@@ -0,0 +1 @@
+contents
"#.to_owned();
    let (mut document, _) = revision_data(diff).document();
    assert!(document.render().contains("new file   a \"b\".txt\n"));
}

#[test]
fn graph_continuations_align_to_the_actual_abbreviated_hash_width() {
    // A deeper graph can retain a repository-specific 12-character abbreviation;
    // continuation rows align after that hash, not after the fixture's seven.
    let output = "* 0123456789ab\x0cHEAD -> refs/heads/main\x0cauthor\x0cdate\x0cmerge\n|\\  \n| * fedcba987654\x0crefs/heads/side\x0cauthor\x0cdate\x0cside\n";
    let (mut document, _) = omashu_emacs::magit::LogData { output: output.into() }.document();
    let rendered = document.render();
    assert!(rendered.contains("             |\\  \n"), "continuation must follow the 12-character hash column: {rendered}");
}

#[test]
fn recorded_graph_log_snapshot_replays_exactly() {
    let case = recorded_graph_log();
    let snapshot = case["snapshots"].as_array().expect("snapshots").iter()
        .find(|snapshot| snapshot["label"] == "graph-log").expect("graph-log snapshot");
    let repository = MagitReplayRepo::from_setup_commands(snapshot["setup_commands"].as_array().expect("setup"))
        .expect("replay repository");
    let mut buffer = Buffer::new();
    buffer.set_default_directory(Some(repository.root().to_path_buf()));
    let mut editor = Editor::new(buffer).expect("editor");
    editor.set_process_environment(repository.environment());

    for notation in ["C-c", "g"] { key(&mut editor, notation); }
    wait_for_status(&mut editor);
    key(&mut editor, "l");
    key(&mut editor, "l");
    wait_for_log(&mut editor);

    assert_eq!(editor.buffer().name(), format!("magit-log: {}", repository.root().file_name().unwrap().to_string_lossy()));
    assert_eq!(editor.buffer().contents(), snapshot["contents"].as_str().expect("contents"));
    let expected_faces: Vec<(usize, usize, String)> = snapshot["buffer_faces"]["faces"].as_array().expect("faces").iter().map(|face| {
        (face[0].as_u64().unwrap() as usize, face[1].as_u64().unwrap() as usize, face[2].as_str().unwrap().to_owned())
    }).collect();
    assert_eq!(editor.magit_buffer_faces(), expected_faces);
}

#[test]
fn log_navigation_and_revision_handle_a_remote_head_and_shared_remote_refs() {
    let repository = support::git_repo::GitRepo::new();
    fs::write(repository.root().join("history.txt"), "root\n").expect("write root");
    repository.git(&["add", "history.txt"]);
    repository.git(&["commit", "-qm", "root"]);
    repository.git(&["checkout", "-qb", "snth"]);
    fs::write(repository.root().join("history.txt"), "root\nmiddle\n").expect("write middle");
    repository.git(&["commit", "-am", "middle"]);
    fs::write(repository.root().join("history.txt"), "root\nmiddle\ntop\n").expect("write top");
    repository.git(&["commit", "-am", "top"]);

    let origin = repository.root().parent().expect("fixture parent").join("origin.git");
    assert!(Command::new("git").args(["init", "--bare", "-q"]).arg(&origin).status().expect("create bare origin").success());
    repository.git(&["remote", "add", "origin", origin.to_str().expect("UTF-8 origin")]);
    repository.git(&["push", "-qu", "origin", "snth"]);
    for branch in ["ththt", "chore/rails-main-upgrade"] {
        repository.git(&["push", "-q", "origin", &format!("HEAD:refs/heads/{branch}")]);
    }
    repository.git(&["push", "-q", "origin", "main"]);
    assert!(Command::new("git").args(["symbolic-ref", "HEAD", "refs/heads/snth"]).current_dir(&origin).status().expect("set origin HEAD").success());
    repository.git(&["fetch", "-q", "origin"]);
    repository.git(&["remote", "set-head", "origin", "-a"]);

    let top = repository.git_output(&["rev-parse", "HEAD"]).trim().to_owned();
    let middle = repository.git_output(&["rev-parse", "HEAD~1"]).trim().to_owned();
    let mut buffer = Buffer::new();
    buffer.set_default_directory(Some(repository.root().to_path_buf()));
    let mut editor = Editor::new(buffer).expect("editor");
    editor.set_process_environment(repository.environment());
    for notation in ["C-c", "g"] { key(&mut editor, notation); }
    wait_for_status(&mut editor);
    key(&mut editor, "l");
    key(&mut editor, "l");
    wait_for_log(&mut editor);

    let log = editor.buffer().contents();
    assert!(log.contains("snth"));
    assert!(log.contains("origin/ththt"));
    assert!(log.contains("origin/chore/rails-main-upgrade"));
    assert!(!log.contains("origin/HEAD"), "Magit hides a remote symbolic HEAD label: {log}");
    key(&mut editor, "n");
    assert_eq!(editor.magit_section_at_point(), Some(("commit".into(), middle[..7].into())));
    key(&mut editor, "p");
    assert_eq!(editor.magit_section_at_point(), Some(("commit".into(), top[..7].into())));
    key(&mut editor, "RET");
    wait_for_revision(&mut editor);
    assert!(editor.buffer().contents().starts_with(&top));
}
