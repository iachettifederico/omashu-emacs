mod support;

use std::{fs, process::Command, str::FromStr};

use my_emacs::{buffer::Buffer, editor::Editor, keys::Key};
use serde_json::Value;
use support::git_repo::MagitReplayRepo;

fn recorded() -> Vec<Value> {
    serde_json::from_str(
        &fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/magit-transient.json"))
            .expect("read transient recording"),
    )
    .expect("parse transient recording")
}

fn optional_git_output(repository: &MagitReplayRepo, arguments: &[&str]) -> String {
    let output = Command::new("git").args(arguments).current_dir(repository.root()).output().expect("run optional replay Git command");
    String::from_utf8_lossy(&output.stdout).trim_end().to_owned()
}

fn open_status(repository: &MagitReplayRepo) -> Editor {
    let mut buffer = Buffer::new();
    buffer.set_default_directory(Some(repository.root().to_path_buf()));
    let mut editor = Editor::new(buffer).expect("editor");
    for key in ["C-c", "g"] { editor.handle_key(Key::from_str(key).expect("recorded key")); }
    let request_id = editor.magit_status_request_id().expect("status request id");
    for (key, arguments) in [
        ("status", &["-c", "core.quotepath=false", "status", "--porcelain=v1", "--branch"][..]),
        ("subject", &["log", "-1", "--format=%s"][..]),
        ("upstream-subject", &["log", "-1", "--format=%s", "@{upstream}"][..]),
        ("unstaged-diff", &["-c", "core.quotepath=false", "diff", "--no-ext-diff", "--unified=3"][..]),
        ("staged-diff", &["-c", "core.quotepath=false", "diff", "--cached", "--no-ext-diff", "--unified=3"][..]),
        ("stashes", &["stash", "list", "--format=%gd %s"][..]),
        ("unpushed", &["log", "--format=%h%x00%D%x00%s", "@{upstream}..HEAD"][..]),
        ("recent", &["log", "-10", "--format=%h%x00%D%x00%s"][..]),
        ("push-remotes", &["config", "--get-regexp", "^branch\\..*\\.pushRemote$"][..]),
        ("push-default", &["config", "--get", "remote.pushDefault"][..]),
        ("push-subject", &["log", "-1", "--format=%s", "@{push}"][..]),
    ] {
        let output = if matches!(key, "push-remotes" | "push-default" | "push-subject") { optional_git_output(repository, arguments) } else { repository.git_output(arguments) };
        editor.deliver_magit_status_result(request_id, key, output);
    }
    editor
}

fn key(editor: &mut Editor, notation: &str) { editor.handle_key(Key::from_str(notation).expect("key")); }

fn recorded_faces(transient: &Value) -> Vec<(usize, usize, String)> {
    transient["faces"].as_array().expect("recorded faces").iter().map(|run| {
        let run = run.as_array().expect("face run");
        (run[0].as_u64().unwrap() as usize, run[1].as_u64().unwrap() as usize, run[2].as_str().unwrap().to_owned())
    }).collect()
}

fn assert_windows(editor: &Editor, snapshot: &Value, context: &str) {
    let expected = snapshot["windows"].as_array().expect("recorded windows");
    let actual = editor.window_snapshots();
    let actual: Vec<_> = actual.iter().map(|window| (window.buffer.clone(), window.edges, window.selected)).collect();
    let expected: Vec<_> = expected.iter().map(|window| {
        let edges: Vec<usize> = window["edges"].as_array().unwrap().iter().map(|edge| edge.as_u64().unwrap() as usize).collect();
        (window["buffer"].as_str().unwrap().to_owned(), <[usize; 4]>::try_from(edges).unwrap(), window["selected"].as_bool().unwrap())
    }).collect();
    assert_eq!(actual, expected, "{context}: windows");
}

/// Popups whose content depends only on the prefix, replayed from real Emacs: text, faces,
/// window placement and C-g restoring the status window.
#[test]
fn recorded_static_popups_replay_text_faces_and_windows() {
    let mut replayed = Vec::new();
    for case in recorded() {
        let name = case["name"].as_str().expect("case name").to_owned();
        let prefix = match name.split(' ').next().unwrap() {
            "commit" if name.contains("closes with C-g") || name.contains("all argument") => "c",
            "log" => "l",
            "diff" => "d",
            "stash" => "z",
            "revert" => "V",
            "push" => "P",
            "pull" => "F",
            "fetch" => "f",
            "branch" => "b",
            // Rebase and ignore carry repository state from later tasks; the commit
            // editor case is replayed in tests/magit_commit.rs.
            _ => continue,
        };
        let snapshots = case["snapshots"].as_array().expect("snapshots");
        let popup = snapshots.iter().find(|snapshot| snapshot["label"] == "popup").expect("popup snapshot");
        let closed = snapshots.iter().find(|snapshot| snapshot["label"] == "closed").expect("closed snapshot");
        let repository = MagitReplayRepo::from_setup_commands(popup["setup_commands"].as_array().expect("setup"))
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        let mut editor = open_status(&repository);
        key(&mut editor, prefix);
        // P, F and f read their repository context asynchronously before the popup opens.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while editor.transient_popup().is_none() && std::time::Instant::now() < deadline {
            editor.poll_processes();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let (text, faces) = editor.transient_popup().unwrap_or_else(|| panic!("{name}: popup open"));
        assert_eq!(text, popup["transient"]["text"].as_str().expect("recorded popup text"), "{name}: popup text");
        let faces: Vec<_> = faces.into_iter().map(|run| (run.start, run.end, run.face.to_owned())).collect();
        assert_eq!(faces, recorded_faces(&popup["transient"]), "{name}: popup faces");
        assert_windows(&editor, popup, &name);
        key(&mut editor, "C-g");
        assert!(editor.transient_popup().is_none(), "{name}: C-g closes the popup");
        assert_windows(&editor, closed, &format!("{name} after C-g"));
        replayed.push(name);
    }
    assert_eq!(replayed, [
        "commit transient closes with C-g", "commit transient all argument toggles", "push transient closes with C-g",
        "pull transient closes with C-g", "fetch transient closes with C-g", "log transient closes with C-g",
        "diff transient closes with C-g", "branch transient closes with C-g", "stash transient closes with C-g", "revert transient closes with C-g",
    ]);
}

/// `-a` is a two-event infix key: `-` waits, `a` toggles `--all`, which then takes the active
/// argument face like the recorded default `--verbose`; toggling again restores it.
#[test]
fn commit_all_infix_toggles_argument_and_face() {
    let case = recorded().into_iter().find(|case| case["name"] == "commit transient all argument toggles").expect("case");
    let popup = &case["snapshots"][0];
    let repository = MagitReplayRepo::from_setup_commands(popup["setup_commands"].as_array().unwrap()).unwrap();
    let mut editor = open_status(&repository);
    key(&mut editor, "c");
    let (text, before) = editor.transient_popup().unwrap();
    let all = text.find("(--all)").map(|byte| text[..byte].chars().count() + 1).expect("--all shown");
    let face_at = |faces: &[my_emacs::transient::FaceRun]| faces.iter().find(|run| run.start == all).map(|run| run.face);
    assert_eq!(face_at(&before), Some("transient-inactive-argument"));
    key(&mut editor, "-");
    assert_eq!(editor.transient_popup().unwrap().1, before, "a pending - changes nothing yet");
    key(&mut editor, "a");
    let (after_text, after) = editor.transient_popup().expect("popup stays open");
    assert_eq!(after_text, text);
    assert_eq!(face_at(&after), Some("transient-argument"));
    key(&mut editor, "-");
    key(&mut editor, "a");
    assert_eq!(editor.transient_popup().unwrap().1, before);
    let windows = editor.window_snapshots();
    key(&mut editor, "x");
    assert_eq!(editor.window_snapshots(), windows, "an unbound key leaves the popup open");
    assert!(editor.transient_popup().is_some());
}
