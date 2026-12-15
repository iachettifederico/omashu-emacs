mod support;

use std::{fs, process::Command, str::FromStr};

use my_emacs::{buffer::Buffer, editor::Editor, keys::Key, render::convert_key};
use serde_json::Value;
use winit::keyboard::{Key as WinitKey, ModifiersState, SmolStr};
use support::git_repo::{GitRepo, MagitReplayRepo};

fn recorded() -> Vec<Value> {
    serde_json::from_str(
        &fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/magit-status.json"))
            .expect("read Magit recording"),
    )
    .expect("parse Magit recording")
}

fn open_status(repository: &MagitReplayRepo) -> Editor {
    let mut buffer = Buffer::new();
    buffer.set_default_directory(Some(repository.root().to_path_buf()));
    let mut editor = Editor::new(buffer).expect("editor");
    for key in ["C-c", "g"] { editor.handle_key(Key::from_str(key).expect("recorded key")); }
    let request_id = editor.magit_status_request_id().expect("status request id");
    // The fixture builder is the Git oracle.  Deliver every read through the
    // public completion boundary, including optional config reads that may fail.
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

fn optional_git_output(repository: &MagitReplayRepo, arguments: &[&str]) -> String {
    let output = Command::new("git").args(arguments).current_dir(repository.root()).output().expect("run optional replay Git command");
    String::from_utf8_lossy(&output.stdout).trim_end().to_owned()
}

fn point_offset(contents: &str, line: usize, column: usize) -> usize {
    contents.lines().take(line.saturating_sub(1)).map(|line| line.chars().count() + 1).sum::<usize>() + column
}

fn visible_recording(snapshot: &Value) -> String {
    snapshot["buffer"].as_str().expect("recorded visible buffer").replace(['▮', '◆'], "")
}

fn deliver_status_from_repository(editor: &mut Editor, repository: &MagitReplayRepo, request_id: u64) {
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
}

#[test]
fn recorded_status_builders_replay_their_setup_commands() {
    let recorded = recorded();

    assert_eq!(recorded.len(), 12, "all recorded S1 cases are retained");
    for case in recorded {
        let name = case["name"].as_str().expect("case name");
        let snapshot = case["snapshots"].as_array().expect("snapshots").first().expect("initial snapshot");
        let commands = snapshot["setup_commands"].as_array().expect("recorded setup commands");
        let repository = MagitReplayRepo::from_setup_commands(commands).unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(repository.git_output(&["log", "--format=%s"]), snapshot["git_log"].as_str().expect("recorded log"), "{name}");
        let head = repository.git_output(&["rev-parse", "--short", "HEAD"]);
        if let Some(status) = case["snapshots"].as_array().expect("snapshots").iter()
            .find_map(|snapshot| snapshot["contents"].as_str().filter(|contents| contents.contains("Unmerged into")))
        {
            assert!(status.contains(&head), "{name}: recorded status contains replayed HEAD hash");
        }
    }
}

fn deliver_status(editor: &mut Editor, request_id: u64, subject: &str, file: &str) {
    deliver_status_document(editor, request_id, &format!("## main\n?? {file}\n"), &format!("{subject}\n"), "", "");
}

fn deliver_status_document(editor: &mut Editor, request_id: u64, status: &str, subject: &str, unstaged_diff: &str, staged_diff: &str) {
    for (key, output) in [
        ("status", status.to_owned()),
        ("subject", subject.to_owned()),
        ("upstream-subject", String::new()),
        ("unstaged-diff", unstaged_diff.to_owned()),
        ("staged-diff", staged_diff.to_owned()),
        ("stashes", String::new()),
        ("unpushed", String::new()),
        ("recent", String::new()),
        ("push-remotes", String::new()),
        ("push-default", String::new()),
        ("push-subject", String::new()),
    ] {
        editor.deliver_magit_status_result(request_id, key, output);
    }
}

fn refresh_status(editor: &mut Editor, status: &str, unstaged_diff: &str, staged_diff: &str) {
    editor.handle_key(Key::from_str("g").expect("refresh key"));
    let request_id = editor.magit_status_request_id().expect("refresh request");
    deliver_status_document(editor, request_id, status, "subject\n", unstaged_diff, staged_diff);
}

fn write_tracked_change(repository: &GitRepo, name: &str) {
    fs::write(repository.root().join(name), "one\ntwo\nthree\n").expect("write tracked file");
    repository.git(&["add", "--", name]);
    repository.git(&["commit", "-qm", "initial"]);
    fs::write(repository.root().join(name), "one changed\ntwo\nthree\n").expect("modify tracked file");
}

fn open_live_status(repository: &GitRepo) -> Editor {
    let mut buffer = Buffer::new();
    buffer.set_default_directory(Some(repository.root().to_path_buf()));
    let mut editor = Editor::new(buffer).expect("editor");
    editor.run_command_by_name("magit-status").expect("open status");
    wait_for_magit(&mut editor);
    editor
}

#[test]
fn gui_control_c_g_opens_status_from_a_gemfile_for_linux_text_payloads() {
    let repository = GitRepo::new();
    let gemfile = repository.root().join("Gemfile");
    fs::write(&gemfile, "source 'https://rubygems.org'\n").expect("write Gemfile");

    for text in [Some("c"), None, Some("\u{3}")] {
        let mut editor = Editor::new(Buffer::open(&gemfile).expect("open Gemfile")).expect("editor");
        let control_c = convert_key(&WinitKey::Character(SmolStr::new("c")), text, ModifiersState::CONTROL).expect("convert Ctrl+C");
        let g = convert_key(&WinitKey::Character(SmolStr::new("g")), Some("g"), ModifiersState::empty()).expect("convert g");
        editor.handle_key(control_c);
        editor.handle_key(g);

        assert!(editor.buffer().name().starts_with("magit: "), "text payload {text:?}: echo {:?}, prompt {:?}", editor.echo_message(), editor.minibuffer().map(|view| view.display_prompt));
    }
}

#[test]
fn stage_hunks_for_quoted_and_non_ascii_file_names() {
    for name in ["café.txt", "two words.txt", "tab\tname.txt", "quote\"name.txt"] {
        let repository = GitRepo::new();
        write_tracked_change(&repository, name);
        let mut editor = open_live_status(&repository);

        editor.goto_magit_section("file", name).unwrap_or_else(|| panic!("status section for {name:?}: {}", editor.buffer().contents()));
        editor.handle_key(Key::from_str("TAB").expect("show hunk"));
        let hunk_point = {
            let contents = editor.buffer().contents().to_owned();
            let hunk = contents.find("@@").expect("rendered hunk");
            contents[..hunk].chars().count()
        };
        editor.goto_char(hunk_point).expect("hunk point");
        editor.handle_key(Key::from_str("s").expect("stage hunk"));
        wait_for_magit(&mut editor);

        let object = format!(":{name}");
        assert_eq!(repository.git_output(&["show", &object]), "one changed\ntwo\nthree\n", "staged hunk for {name:?}");
        assert!(editor.buffer().contents().contains(name), "refreshed status includes {name:?}");
    }
}

#[test]
fn declining_discard_of_an_unstaged_file_preserves_file_index_and_status() {
    let repository = GitRepo::new();
    write_tracked_change(&repository, "tracked.txt");
    let mut editor = open_live_status(&repository);
    let before_contents = fs::read_to_string(repository.root().join("tracked.txt")).expect("read worktree file");
    let before_index = repository.git_output(&["show", ":tracked.txt"]);
    let before_status = editor.buffer().contents().to_owned();

    editor.goto_magit_section("file", "tracked.txt").expect("unstaged file section");
    editor.handle_key(Key::from_str("k").expect("discard"));
    editor.handle_key(Key::from_str("n").expect("decline discard"));

    assert_eq!(fs::read_to_string(repository.root().join("tracked.txt")).expect("read worktree file"), before_contents);
    assert_eq!(repository.git_output(&["show", ":tracked.txt"]), before_index);
    assert_eq!(editor.buffer().contents(), before_status);
}

#[test]
fn discard_untracked_file_uses_magits_trash_prompt_and_respects_answer() {
    // magit-discard-files--delete uses `trash` with the default
    // `magit-delete-by-moving-to-trash` (magit-apply.el:616-627), and
    // magit-confirm-files renders it as `Trash "<file>"?` (magit-base.el:839-851).
    for (answer, remains) in [("y", false), ("n", true)] {
        let data_home = tempfile::tempdir().expect("temporary XDG data home");
        // SAFETY: this test is the only Magit test that reads XDG_DATA_HOME.
        unsafe { std::env::set_var("XDG_DATA_HOME", data_home.path()); }
        let repository = GitRepo::new();
        let path = repository.root().join("untracked.txt");
        fs::write(&path, "untracked\n").expect("write untracked file");
        let mut editor = open_live_status(&repository);

        editor.goto_magit_section("file", "untracked.txt").expect("untracked file section");
        editor.handle_key(Key::from_str("k").expect("discard"));
        assert_eq!(editor.minibuffer().expect("discard prompt").display_prompt, "Trash \"untracked.txt\"? (y or n) ");
        editor.handle_key(Key::from_str(answer).expect("answer"));
        if answer == "y" { wait_for_magit(&mut editor); }

        assert_eq!(path.exists(), remains, "{answer} answer");
        let trashed = data_home.path().join("Trash/files/untracked.txt");
        assert_eq!(trashed.exists(), answer == "y", "{answer} trash result");
        if answer == "y" {
            assert_eq!(fs::read_to_string(&trashed).expect("trashed contents"), "untracked\n");
        }
    }
}

#[test]
fn status_refresh_keeps_the_same_section_and_relative_column() {
    let mut editor = Editor::new(Buffer::new()).expect("editor");
    editor.run_command_by_name("magit-status").expect("open status");
    let request_id = editor.magit_status_request_id().expect("status request");
    deliver_status_document(&mut editor, request_id, "## main\n M first.txt\n M second.txt\n", "subject\n", "", "");
    editor.goto_magit_section("file", "second.txt").expect("second file");
    let start = editor.buffer().point_char_index();
    editor.goto_char(start + 4).expect("file column");

    refresh_status(&mut editor, "## main\n M first.txt\n M second.txt\n", "", "");

    assert_eq!(editor.magit_section_at_point(), Some(("file".into(), "second.txt".into())));
    assert_eq!(editor.buffer().point_char_index(), editor.buffer().contents().find("modified   second.txt").expect("second file heading") + 4);
}

#[test]
fn status_refresh_uses_successor_then_predecessor_then_parent_for_missing_sections() {
    let mut editor = Editor::new(Buffer::new()).expect("editor");
    editor.run_command_by_name("magit-status").expect("open status");
    let request_id = editor.magit_status_request_id().expect("status request");
    deliver_status_document(&mut editor, request_id, "## main\n?? first.txt\n?? second.txt\n?? third.txt\n", "subject\n", "", "");

    editor.goto_magit_section("file", "second.txt").expect("middle file");
    refresh_status(&mut editor, "## main\n?? first.txt\n?? third.txt\n", "", "");
    assert_eq!(editor.magit_section_at_point(), Some(("file".into(), "third.txt".into())), "next sibling wins");

    editor.goto_magit_section("file", "third.txt").expect("last file");
    refresh_status(&mut editor, "## main\n?? first.txt\n", "", "");
    assert_eq!(editor.magit_section_at_point(), Some(("file".into(), "first.txt".into())), "previous sibling follows when no next sibling exists");

    let unstaged_diff = "diff --git a/first.txt b/first.txt\nindex 0000000..1111111 100644\n--- a/first.txt\n+++ b/first.txt\n@@ -1 +1 @@\n-old\n+new\n";
    refresh_status(&mut editor, "## main\n M first.txt\n", unstaged_diff, "");
    editor.goto_magit_section("file", "first.txt").expect("file section");
    editor.handle_key(Key::from_str("TAB").expect("show hunk"));
    let hunk = editor.buffer().contents().find("@@").expect("hunk");
    editor.goto_char(hunk).expect("hunk point");
    refresh_status(&mut editor, "## main\n M first.txt\n", "", "");
    assert_eq!(editor.magit_section_at_point(), Some(("file".into(), "first.txt".into())), "parent follows when a hunk disappears");
}

#[test]
fn status_refresh_moves_a_staged_file_to_the_staged_section_heading() {
    let mut editor = Editor::new(Buffer::new()).expect("editor");
    editor.run_command_by_name("magit-status").expect("open status");
    let request_id = editor.magit_status_request_id().expect("status request");
    deliver_status_document(&mut editor, request_id, "## main\n M moved.txt\n", "subject\n", "", "");
    editor.goto_magit_section("file", "moved.txt").expect("unstaged file");

    refresh_status(&mut editor, "## main\nM  moved.txt\n", "", "");

    assert_eq!(editor.magit_section_at_point(), Some(("staged".into(), "nil".into())), "Magit falls back through the vanished file's parent to the related staged section");
}

#[test]
fn only_the_newest_in_flight_status_request_renders() {
    let fixture = recorded().into_iter().find(|case| case["name"] == "status layout level two").expect("layout fixture");
    let snapshot = &fixture["snapshots"][0];
    let repository = MagitReplayRepo::from_setup_commands(snapshot["setup_commands"].as_array().expect("setup commands")).expect("replay repository");
    let mut buffer = Buffer::new();
    buffer.set_default_directory(Some(repository.root().to_path_buf()));
    let mut editor = Editor::new(buffer).expect("editor");

    // Start both gathers before polling any Git completion. The test handoff then
    // deliberately delivers the old gather after the new one.
    editor.run_command_by_name("magit-status").expect("first status request");
    let older = editor.magit_status_request_id().expect("first request id");
    editor.run_command_by_name("magit-status").expect("second status request");
    let newer = editor.magit_status_request_id().expect("second request id");
    assert!(newer > older, "two unpolled gathers have distinct request ids");

    deliver_status(&mut editor, newer, "new status", "new.txt");
    deliver_status(&mut editor, older, "old status", "old.txt");

    assert_eq!(editor.buffer().contents(), "Head:     main new status\n\nUntracked files (1)\nnew.txt\n\n");
    assert_eq!(editor.magit_section_at_point(), Some(("untracked".into(), "nil".into())));
}

#[test]
fn recorded_navigation_and_folding_replay_visible_snapshots() {
    let source = fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/magit-status.cases.el"))
        .expect("read recorded actions");
    let recorded = recorded();
    let cases = source.split("(:name ").skip(1).map(|case| {
        let name = case.split('"').nth(1).expect("case name");
        let actions = case.split(":actions ").nth(1).expect("case actions").split("))").next().expect("actions end");
        (name, actions)
    }).filter(|(_, actions)| {
        let keys = actions.split(":keys ").skip(1).filter_map(|action| action.split('"').nth(1));
        let keys = keys.collect::<Vec<_>>();
        !keys.is_empty() && keys.iter().all(|key| matches!(*key, "n" | "p" | "TAB"))
    });

    let mut replayed = Vec::new();
    for (name, actions) in cases {
        let case = recorded.iter().find(|case| case["name"].as_str() == Some(name)).expect("JSON case for recorded action");
        let snapshots = case["snapshots"].as_array().expect("snapshots");
        let repository = MagitReplayRepo::from_setup_commands(snapshots[0]["setup_commands"].as_array().expect("setup commands"))
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        let mut editor = open_status(&repository);

        for action in actions.split("(:").skip(1) {
            let fields = format!("(:{action}");
            // Each action names the snapshot it produced; look it up by label, not by position
            // (recordings differ in whether they start with an opening snapshot).
            let label = fields.split(":snapshot ").nth(1).and_then(|value| value.split('"').nth(1));
            let labelled = label.map(|label| snapshots.iter().find(|snapshot| snapshot["label"].as_str() == Some(label)).unwrap_or_else(|| panic!("{name}: snapshot {label} recorded")));
            if let Some(command) = fields.split(":command ").nth(1).and_then(|value| value.split_whitespace().next()) {
                let Some(target) = labelled else { continue; };
                let section = &target["section"];
                editor.goto_magit_section(section["type"].as_str().expect("section type"), section["value"].as_str().expect("section value"))
                    .unwrap_or_else(|| panic!("{name}: command {command} target is a rendered section"));
                let point = &target["point"];
                let recorded_point = point_offset(&editor.buffer().contents(), point["line"].as_u64().unwrap() as usize, point["column"].as_u64().unwrap() as usize);
                editor.goto_char(recorded_point).expect("recorded command point");
                assert_eq!(editor.magit_section_at_point(), Some((section["type"].as_str().unwrap().into(), section["value"].as_str().unwrap().into())), "{name}: command target section");
            }
            if let Some(keys) = fields.split(":keys ").nth(1).and_then(|value| value.split('"').nth(1)) {
                for key in keys.split_whitespace() {
                    editor.handle_key(Key::from_str(key).expect("recorded key"));
                    assert!(editor.echo_message().is_empty(), "{name}: key {key} was dispatched");
                }
            }
            if let Some(snapshot) = labelled {
                assert_eq!(editor.buffer().contents(), visible_recording(snapshot), "{name}: visible text at {}", snapshot["label"]);
                let point = &snapshot["point"];
                let actual = editor.buffer().point_char_index();
                assert_eq!(actual, point_offset(&editor.buffer().contents(), point["line"].as_u64().unwrap() as usize, point["column"].as_u64().unwrap() as usize), "{name}: point at {}", snapshot["label"]);
                assert_eq!(editor.magit_section_at_point(), Some((snapshot["section"]["type"].as_str().unwrap().into(), snapshot["section"]["value"].as_str().unwrap().into())), "{name}: section at {}", snapshot["label"]);
            }
        }
        replayed.push(name.to_owned());
    }
    assert_eq!(replayed, ["next and previous status sections", "tab folds file and section"], "selected action keys are limited to n, p, TAB");
}

fn wait_for_magit(editor: &mut Editor) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    let mut idle_since = None;
    while std::time::Instant::now() < deadline {
        let changed = editor.poll_processes();
        if changed || editor.git_live_count() != 0 || editor.buffer().contents().starts_with("Loading status") {
            idle_since = None;
        } else if idle_since.get_or_insert_with(std::time::Instant::now).elapsed() >= std::time::Duration::from_millis(20) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("Magit Git work did not finish");
}

fn assert_magit_snapshot(editor: &Editor, snapshot: &Value, case: &str) {
    assert_eq!(editor.buffer().contents(), visible_recording(snapshot), "{case}: visible text at {}", snapshot["label"]);
    let point = &snapshot["point"];
    assert_eq!(editor.buffer().point_char_index(), point_offset(&editor.buffer().contents(), point["line"].as_u64().unwrap() as usize, point["column"].as_u64().unwrap() as usize), "{case}: point at {}", snapshot["label"]);
    let section = &snapshot["section"];
    assert_eq!(editor.magit_section_at_point(), Some((section["type"].as_str().unwrap().into(), section["value"].as_str().unwrap().into())), "{case}: section at {}", snapshot["label"]);
    assert_eq!(editor.minibuffer().map(|view| view.display_prompt).unwrap_or_default(), snapshot["display_prompt"].as_str().unwrap_or_default(), "{case}: prompt at {}", snapshot["label"]);
}

#[test]
fn recorded_stage_unstage_and_discard_actions_replay_every_snapshot() {
    let source = fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/magit-status.cases.el")).expect("read recorded actions");
    let selected = source.split("(:name ").skip(1).filter_map(|case| {
        let name = case.split('"').nth(1)?;
        let actions = case.split(":actions ").nth(1)?.split("))").next()?;
        actions.split(":keys ").skip(1).filter_map(|action| action.split('"').nth(1)).any(|keys| keys.split_whitespace().any(|key| matches!(key, "s" | "u" | "k"))).then_some(name)
    }).collect::<Vec<_>>();
    assert_eq!(selected, ["stage and unstage file", "stage and unstage hunk", "discard unstaged file confirmation"]);
    let recorded = recorded();

    for name in selected {
        let case = recorded.iter().find(|case| case["name"].as_str() == Some(name)).expect("JSON case for recorded action");
        let snapshots = case["snapshots"].as_array().expect("snapshots");
        let repository = MagitReplayRepo::from_setup_commands(snapshots[0]["setup_commands"].as_array().expect("setup commands")).unwrap_or_else(|error| panic!("{name}: {error}"));
        let mut buffer = Buffer::new();
        buffer.set_default_directory(Some(repository.root().to_path_buf()));
        let mut editor = Editor::new(buffer).expect("editor");
        editor.run_command_by_name("magit-status").expect("open status");
        wait_for_magit(&mut editor);

        if name == "stage and unstage hunk" {
            editor.goto_magit_section("file", "tracked.txt").expect("hunk file");
            editor.handle_key(Key::from_str("TAB").expect("TAB"));
            let contents = editor.buffer().contents();
            let hunk = contents.find("@@").expect("rendered hunk");
            let hunk = contents[..hunk].chars().count();
            editor.goto_char(hunk + 5).expect("hunk body point");
            assert_magit_snapshot(&editor, snapshots.iter().find(|snapshot| snapshot["label"] == "hunk").expect("hunk snapshot"), name);
        } else {
            editor.goto_magit_section("file", "tracked.txt").expect("file");
            if name == "discard unstaged file confirmation" {
                let snapshot = snapshots.iter().find(|snapshot| snapshot["label"] == "confirm").expect("confirm snapshot");
                let point = &snapshot["point"];
                let point = point_offset(&editor.buffer().contents(), point["line"].as_u64().unwrap() as usize, point["column"].as_u64().unwrap() as usize);
                editor.goto_char(point).expect("discard file point");
            }
        }

        for key in match name {
            "stage and unstage file" | "stage and unstage hunk" => ["s", "u"].as_slice(),
            "discard unstaged file confirmation" => ["k", "y"].as_slice(),
            _ => unreachable!(),
        } {
            editor.handle_key(Key::from_str(key).expect("recorded key"));
            if *key == "k" {
                assert_magit_snapshot(&editor, snapshots.iter().find(|snapshot| snapshot["label"] == "confirm").expect("confirm snapshot"), name);
            } else if *key == "y" || *key == "s" || *key == "u" {
                wait_for_magit(&mut editor);
                let label = if *key == "s" { "staged" } else if *key == "u" { "unstaged" } else { "discarded" };
                assert_magit_snapshot(&editor, snapshots.iter().find(|snapshot| snapshot["label"] == label).expect("result snapshot"), name);
                if *key == "s" && name == "stage and unstage file" { editor.goto_magit_section("file", "staged.txt").expect("staged file"); }
                if *key == "s" && name == "stage and unstage hunk" {
                    editor.goto_magit_section("file", "staged.txt").expect("staged hunk file");
                    editor.handle_key(Key::from_str("TAB").expect("TAB"));
                    let contents = editor.buffer().contents();
                    let hunk = contents.find("@@").expect("staged hunk");
                    let hunk = contents[..hunk].chars().count();
                    editor.goto_char(hunk + 5).expect("staged hunk body point");
                }
            }
        }
    }
}

#[test]
fn recorded_visit_refresh_and_quit_actions_replay() {
    let source = fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/magit-status.cases.el"))
        .expect("read recorded actions");
    let recorded = recorded();
    let selected = source.split("(:name ").skip(1).filter_map(|case| {
        let name = case.split('"').nth(1)?;
        let actions = case.split(":actions ").nth(1)?.split("))").next()?;
        let keys = actions.split(":keys ").skip(1).filter_map(|action| action.split('"').nth(1));
        keys.into_iter().any(|keys| keys.split_whitespace().any(|key| matches!(key, "RET" | "g" | "q"))).then_some((name, actions))
    });

    let mut replayed = Vec::new();
    for (name, actions) in selected {
        let case = recorded.iter().find(|case| case["name"].as_str() == Some(name)).expect("JSON case for recorded action");
        let snapshots = case["snapshots"].as_array().expect("snapshots");
        let repository = MagitReplayRepo::from_setup_commands(snapshots[0]["setup_commands"].as_array().expect("setup commands"))
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        let mut buffer = Buffer::new();
        buffer.set_default_directory(Some(repository.root().to_path_buf()));
        let mut editor = Editor::new(buffer).expect("editor");
        if actions.contains(":keys \"q\"") {
            editor.get_or_create_buffer(" *magit-left*");
            editor.select_or_create_buffer(" *magit-left*");
            editor.run_command_by_name("split-window-right").expect("recorded split");
            editor.run_command_by_name("other-window").expect("recorded right window");
            editor.select_or_create_buffer(" *magit-right*");
            editor.run_command_by_name("other-window").expect("recorded left window");
        }
        editor.run_command_by_name("magit-status").expect("open status");
        let request_id = editor.magit_status_request_id().expect("status request");
        deliver_status_from_repository(&mut editor, &repository, request_id);

        if actions.contains("magit-record-goto-file") {
            editor.goto_magit_section("file", "tracked.txt").expect("recorded file target");
        }
        if actions.contains("magit-record-goto-hunk") {
            editor.goto_magit_section("file", "tracked.txt").expect("recorded hunk file target");
            editor.handle_key(Key::from_str("TAB").expect("TAB"));
            let hunk = editor.buffer().contents().find("@@").expect("rendered hunk");
            editor.goto_char(hunk + 3).expect("recorded hunk target");
        }
        if actions.contains("magit-record-external-change") {
            fs::write(repository.root().join("external.txt"), "external\n").expect("recorded external change");
        }
        let keys = actions.split(":keys ").skip(1).filter_map(|action| action.split('"').nth(1));
        for key in keys.flat_map(str::split_whitespace) {
            editor.handle_key(Key::from_str(key).expect("recorded key"));
            if key == "g" {
                let request_id = editor.magit_status_request_id().expect("refresh request");
                deliver_status_from_repository(&mut editor, &repository, request_id);
            }
        }
        let snapshot = snapshots.last().expect("recorded result");
        assert_eq!(editor.buffer().contents(), visible_recording(snapshot), "{name}: visible buffer");
        let expected_windows = snapshot["windows"].as_array();
        if let Some(expected_windows) = expected_windows {
            let actual = editor.window_snapshots();
            assert_eq!(actual.len(), expected_windows.len(), "{name}: window count");
            for (actual, expected) in actual.iter().zip(expected_windows) {
                assert_eq!(actual.buffer, expected["buffer"].as_str().expect("window buffer"), "{name}: window buffer");
                let edges: [usize; 4] = expected["edges"].as_array().expect("window edges").iter()
                    .map(|edge| edge.as_u64().unwrap() as usize).collect::<Vec<_>>().try_into().expect("four window edges");
                assert_eq!(actual.edges, edges, "{name}: window edges");
                assert_eq!(actual.selected, expected["selected"].as_bool().expect("window selected"), "{name}: selected window");
            }
        }
        replayed.push(name);
    }
    assert_eq!(replayed, ["full frame status and quit restores split", "return visits file", "return visits hunk line", "refresh shows external change"]);
}
