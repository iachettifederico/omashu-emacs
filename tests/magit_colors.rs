mod support;

use std::{fs, process::Command, str::FromStr};

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::Key, theme::{Rgb, Theme}};
use serde_json::Value;
use support::git_repo::MagitReplayRepo;

fn fixture_status() -> Value {
    let cases: Vec<Value> = serde_json::from_str(&fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/magit-status.json")).expect("read status fixture")).expect("parse status fixture");
    cases.into_iter().find(|case| case["name"] == "status layout level two").expect("layout fixture")
}

fn optional_git_output(repository: &MagitReplayRepo, arguments: &[&str]) -> String {
    let output = Command::new("git").args(arguments).current_dir(repository.root()).output().expect("run fixture git read");
    String::from_utf8_lossy(&output.stdout).trim_end().to_owned()
}

fn open_status(repository: &MagitReplayRepo) -> Editor {
    let mut buffer = Buffer::new();
    buffer.set_default_directory(Some(repository.root().to_path_buf()));
    let mut editor = Editor::new(buffer).expect("editor");
    for key in ["C-c", "g"] { editor.handle_key(Key::from_str(key).expect("status key")); }
    let request_id = editor.magit_status_request_id().expect("status request");
    for (key, arguments) in omashu_emacs::editor::MAGIT_STATUS_READS.iter().copied() {
        editor.deliver_magit_status_result(request_id, key, optional_git_output(repository, arguments));
    }
    editor
}

fn face_for(inputs: &[omashu_emacs::render::WindowRenderInput], needle: &str) -> String {
    inputs.iter().find_map(|input| {
        input.lines.iter().enumerate().find_map(|(line, text)| {
            let start = text.find(needle)?;
            let start = text[..start].chars().count();
            input.face_runs.iter().find(|run| run.line == line && run.start <= start && start < run.end).map(|run| run.face.clone())
        })
    }).unwrap_or_else(|| panic!("no rendered face for {needle:?}"))
}

#[test]
fn magit_status_and_transient_faces_reach_every_rendered_window() {
    let status = fixture_status();
    let repository = MagitReplayRepo::from_setup_commands(status["snapshots"][0]["setup_commands"].as_array().expect("setup")).expect("fixture repository");
    let mut editor = open_status(&repository);
    let inputs = editor.render_window_inputs(120, 40);

    assert_eq!(face_for(&inputs, "427f8c2"), "magit-hash");
    assert_eq!(face_for(&inputs, "Unstaged changes"), "magit-section-heading");
    assert_eq!(face_for(&inputs, "origin/main"), "magit-branch-remote");
    editor.goto_magit_section("file", "tracked.txt").expect("unstaged file");
    editor.handle_key(Key::from_str("TAB").expect("expand hunk"));
    let hunk = editor.buffer().contents().find("@@").expect("visible hunk heading");
    editor.goto_char(0).expect("non-current hunk");
    let inputs = editor.render_window_inputs(120, 40);
    assert_eq!(face_for(&inputs, "+unstaged line"), "magit-diff-added");
    assert_eq!(face_for(&inputs, " base"), "magit-diff-context");
    assert!(inputs.iter().flat_map(|input| input.face_runs.iter()).all(|run| run.face != "default"), "plain cells retain the default by omission");

    editor.goto_char(hunk).expect("current hunk");
    let inputs = editor.render_window_inputs(120, 40);
    assert_eq!(face_for(&inputs, "+unstaged line"), "magit-diff-added-highlight");
    assert_eq!(face_for(&inputs, " base"), "magit-diff-context-highlight");

    editor.handle_key(Key::from_str("c").expect("commit popup key"));
    let popup_inputs = editor.render_window_inputs(120, 40);
    let popup = popup_inputs.iter().find(|input| input.buffer_name == " *transient*").expect("popup render input");
    let key = popup.lines.iter().enumerate().find_map(|(line, text)| {
        let start = text.find('c')?;
        let start = text[..start].chars().count();
        popup.face_runs.iter().find(|run| run.line == line && run.start <= start && start < run.end).map(|run| run.face.as_str())
    }).expect("popup key face");
    assert_eq!(key, "transient-key-stay");

    let theme = Theme::load();
    let hash = theme.face("magit-hash");
    assert_eq!(hash.foreground, Rgb(0x5b, 0x62, 0x68));
    assert!(!hash.bold);
    let heading = theme.face("magit-section-heading");
    assert_eq!(heading.foreground, Rgb(0x96, 0xcb, 0xfe));
    assert!(heading.bold);
    let added = theme.face("magit-diff-added");
    assert_eq!(added.foreground, Rgb(0x86, 0xcc, 0x4c));
    assert_eq!(added.background, Some(Rgb(0x10, 0x19, 0x09)));
    let added_highlight = theme.face("magit-diff-added-highlight");
    assert_eq!(added_highlight.foreground, Rgb(0xa8, 0xff, 0x60));
    assert_eq!(added_highlight.background, Some(Rgb(0x21, 0x33, 0x13)));
    let context = theme.face("magit-diff-context");
    assert_eq!(context.foreground, Rgb(0x93, 0x91, 0x8b));
    let context_highlight = theme.face("magit-diff-context-highlight");
    assert_eq!(context_highlight.foreground, Rgb(0xf6, 0xf3, 0xe8));
    let key = theme.face("transient-key-stay");
    assert_eq!(key.foreground, Rgb(0xdd, 0xff, 0xdd));
}
