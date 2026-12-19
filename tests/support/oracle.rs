// Shared by many test binaries; each uses only some helpers.
#![allow(dead_code)]
//! Shared replay support for recorded Emacs fixture cases.
//!
//! Integration tests call [`replay_group`] for their fixture group, assert the
//! report has the intended skip allow-list, and assert it has no mismatches.
//! [`replay_group_with`] is available for harness self-tests that adjust an
//! expectation in memory.

use std::{fs, path::PathBuf, process::Command, str::FromStr, time::{Duration, Instant}};

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::Key};
use regex::Regex;

#[derive(Clone, Debug)]
pub struct Expectation {
    after: String,
    kill: Option<String>,
    error: Option<String>,
}

impl Expectation {
    /// Returns this expected result with only its rendered buffer changed.
    pub fn with_after(mut self, after: impl Into<String>) -> Self {
        self.after = after.into();
        self
    }
}

#[derive(Debug)]
pub struct Case {
    pub name: String,
}

#[derive(Debug)]
pub struct ReplayReport {
    skipped: Vec<String>,
    replayed: usize,
    divergences: Vec<Divergence>,
    mismatches: Vec<String>,
}

/// The actual result for a case intentionally marked `:diverge` in its case file.
/// Tests must assert this against the spec-approved behavior instead of the Emacs recording.
#[derive(Debug)]
pub struct Divergence {
    pub name: String,
    pub reason: String,
    pub after: String,
    pub kill: Option<String>,
    pub error: Option<String>,
}

/// Converts recorded one-based SGR terminal cells at the replay boundary into the
/// renderer's shared frame-cell convention (M10 verify finding 1).
fn terminal_mouse_position(sgr: &regex::Captures<'_>, name: &str) -> Result<omashu_emacs::mouse::MousePosition, String> {
    let column = sgr[2].parse().map_err(|error| format!("{name}: SGR column: {error}"))?;
    let row = sgr[3].parse().map_err(|error| format!("{name}: SGR row: {error}"))?;
    Ok(omashu_emacs::mouse::MousePosition::terminal_cell(column, row))
}

impl ReplayReport {
    /// Cases with setup the harness cannot reproduce, for an explicit test allow-list.
    pub fn skipped(&self) -> &[String] { &self.skipped }

    /// Number of fixture cases whose actions were replayed.
    pub fn replayed_count(&self) -> usize { self.replayed }

    /// Results excluded from fixture comparison because their case has `:diverge`.
    pub fn divergences(&self) -> &[Divergence] { &self.divergences }

    /// Human-readable field mismatches, including fixture case names.
    pub fn mismatches(&self) -> &[String] { &self.mismatches }
}

/// Loads and replays `fixtures/<group>.cases.el` against `fixtures/<group>.json`.
pub fn replay_group(group: &str) -> Result<ReplayReport, String> {
    replay_group_with(group, |_, expected| expected)
}

/// Replays the committed SGR mouse recording without case-name dispatch.  The case form supplies
/// setup (notably whether the terminal recording displayed a number gutter), timings, and bytes.
pub fn replay_mouse() -> Result<ReplayReport, String> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures");
    let source = fs::read_to_string(root.join("mouse.cases.el")).map_err(|error| error.to_string())?;
    let recorded: Vec<serde_json::Value> = serde_json::from_str(&fs::read_to_string(root.join("mouse.json")).map_err(|error| error.to_string())?).map_err(|error| error.to_string())?;
    let mut report = ReplayReport { skipped: Vec::new(), replayed: 0, divergences: Vec::new(), mismatches: Vec::new() };
    let event_re = Regex::new(r#"\(([0-9.]+)\s+\"([^\"]+)\"\)"#).unwrap();
    let sgr_re = Regex::new(r"\x1b\[<(\d+);(\d+);(\d+)([Mm])").unwrap();
    for form in top_level_case_forms(&source) {
        let fields = fields(&form); let name = string_field(&fields, ":name")?; let before = string_field(&fields, ":before")?;
        let mut editor = editor_from_markers(&before)?; editor.set_frame_size(80, 24);
        let setup = fields.iter().find(|(key, _)| key == ":setup").map(|(_, value)| value.as_str()).unwrap_or("");
        let gutter = apply_mouse_setup(&mut editor, setup)?;
        let actions = fields.iter().find(|(key, _)| key == ":actions").ok_or_else(|| format!("{name}: no actions"))?.1.as_str();
        let mut now = Duration::ZERO;
        for event in event_re.captures_iter(actions) {
            now += Duration::from_secs_f64(event[1].parse::<f64>().map_err(|error| error.to_string())?);
            let bytes = event[2].replace("\\e", "\x1b");
            for sgr in sgr_re.captures_iter(&bytes) {
                let code: u8 = sgr[1].parse().map_err(|error| format!("{name}: SGR button: {error}"))?;
                let position = terminal_mouse_position(&sgr, &name)?;
                let kind = if &sgr[4] == "m" { omashu_emacs::mouse::MouseEventKind::Up } else if code & 32 != 0 { omashu_emacs::mouse::MouseEventKind::Drag } else { omashu_emacs::mouse::MouseEventKind::Down };
                editor.handle_mouse_with_gutter(omashu_emacs::mouse::MouseEvent::new(kind, position, omashu_emacs::keys::Modifiers::default(), now), gutter);
            }
        }
        let snapshot = recorded.iter().find(|value| value.get("name").and_then(serde_json::Value::as_str) == Some(&name)).and_then(|value| value.get("snapshots")).and_then(serde_json::Value::as_array).and_then(|items| items.last()).ok_or_else(|| format!("{name}: no recorded snapshot"))?;
        compare(&mut report.mismatches, &name, "after", snapshot.get("after").and_then(serde_json::Value::as_str).ok_or("missing after")?, &render(&editor));
        let buffer = editor.buffer();
        compare(&mut report.mismatches, &name, "point", &snapshot.get("point").and_then(serde_json::Value::as_u64).unwrap_or_default().to_string(), &buffer.point_char_index().to_string());
        let expected_mark = snapshot.get("mark").and_then(serde_json::Value::as_u64).map(|value| value.to_string());
        let actual_mark = buffer.mark_char_index().map(|value| value.to_string()); compare_option(&mut report.mismatches, &name, "mark", &expected_mark, &actual_mark);
        if snapshot.get("active").and_then(serde_json::Value::as_bool) != Some(buffer.region_active()) { report.mismatches.push(format!("{name}: active region differs")); }
        let expected_region = snapshot.get("region").and_then(serde_json::Value::as_str).map(str::to_owned); compare_option(&mut report.mismatches, &name, "region", &expected_region, &buffer.region_text());
        drop(buffer);
        let selected = editor.window_layout(80, 24).into_iter().find(|window| window.selected).map(|window| [window.edges[0], window.edges[1].saturating_sub(1), window.edges[2], window.edges[3].saturating_sub(1)]);
        if selected.as_ref() != snapshot.get("selected_window").and_then(serde_json::Value::as_array).map(|edges| [edges[0].as_u64().unwrap() as usize, edges[1].as_u64().unwrap() as usize, edges[2].as_u64().unwrap() as usize, edges[3].as_u64().unwrap() as usize]).as_ref() { report.mismatches.push(format!("{name}: selected window differs")); }
        report.replayed += 1;
    }
    Ok(report)
}

/// Replays the recorded mouse S4 targets with their fixture setup forms interpreted
/// strictly. The interpreter accepts only the forms present in mouse-targets.cases.el.
pub fn replay_mouse_targets() -> Result<ReplayReport, String> {
    replay_mouse_s4("mouse-targets", true)
}

/// Replays the recorded Ivy candidate interactions and checks the semantic completion
/// state rather than terminal rendering bytes.
pub fn replay_mouse_candidates() -> Result<ReplayReport, String> {
    replay_mouse_s4("mouse-candidates", false)
}

fn replay_mouse_s4(group: &str, targets: bool) -> Result<ReplayReport, String> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures");
    let source = fs::read_to_string(root.join(format!("{group}.cases.el"))).map_err(|error| error.to_string())?;
    let recorded: Vec<serde_json::Value> = serde_json::from_str(&fs::read_to_string(root.join(format!("{group}.json"))).map_err(|error| error.to_string())?).map_err(|error| error.to_string())?;
    let event_re = Regex::new(r#"\(([0-9.]+)\s+\"([^\"]+)\"\)"#).unwrap();
    let sgr_re = Regex::new(r"\x1b\[<(\d+);(\d+);(\d+)([Mm])").unwrap();
    let mut report = ReplayReport { skipped: Vec::new(), replayed: 0, divergences: Vec::new(), mismatches: Vec::new() };
    for form in top_level_case_forms(&source) {
        let case_fields = fields(&form);
        let name = string_field(&case_fields, ":name")?;
        let before = string_field(&case_fields, ":before")?;
        let setup = case_fields.iter().find(|(key, _)| key == ":setup").map(|(_, value)| value.as_str()).unwrap_or("");
        let (temporary, dired_root, ivy_root) = mouse_s4_fixture()?;
        let mut editor = editor_from_markers(&before)?;
        // M14: C-x b is consult-buffer now; these M10 recordings ran Ivy's switch-to-buffer on C-x b.
        if !targets { editor.bind_global("C-x b", "switch-to-buffer").map_err(|error| error.to_string())?; }
        // The M10 file clicks name candidate rows made under Ivy's longer list.
        // Keep their row semantics against M14's shorter Vertico list.
        let find_file_case = !targets && name.starts_with("ivy find-file ");
        editor.set_frame_size(80, if find_file_case { 21 } else { 24 });
        if targets && !before.is_empty() {
            editor.select_or_create_buffer("*mouse-record*");
            editor.insert_current_text(&before.replace(['▮', '◆'], ""));
            editor.goto_char(0)?;
        }
        setup_mouse_s4(&mut editor, setup, targets, &dired_root, &ivy_root)?;
        let expected = recorded.iter().find(|value| value.get("name").and_then(serde_json::Value::as_str) == Some(&name)).ok_or_else(|| format!("{name}: no JSON result"))?;
        let actions = case_fields.iter().find(|(key, _)| key == ":actions").ok_or_else(|| format!("{name}: no actions"))?.1.as_str();
        let mut now = Duration::ZERO;
        let mut last_completion = None;
        let mut file_candidates = Vec::new();
        let mut clicked_file_candidate = None;
        for action in top_level_case_forms(actions) {
            for event in event_re.captures_iter(&action) {
                now += Duration::from_secs_f64(event[1].parse::<f64>().map_err(|error| error.to_string())?);
                if !targets && event[2].contains("\\C-x\\C-f") {
                    editor.prompt_find_file(ivy_root.clone());
                    file_candidates = editor.minibuffer().into_iter().flat_map(|view| view.candidates).map(|candidate| candidate.text).collect();
                }
                if !targets && event[2].contains("\\C-xb") { editor.handle_key(Key::from_str("C-x").expect("static key")); editor.handle_key(Key::from_str("b").expect("static key")); }
                for sgr in sgr_re.captures_iter(event[2].replace("\\e", "\x1b").as_str()) {
                    let code: u8 = sgr[1].parse().map_err(|error| format!("{name}: invalid SGR button: {error}"))?;
                    let mut position = terminal_mouse_position(&sgr, &name)?;
                    // Rebase the Ivy fixture's rows onto the shorter Vertico list:
                    // terminal row 16 was Ivy's first candidate and is Vertico's first too.
                    if find_file_case { position.row = position.row.saturating_sub(1); }
                    if find_file_case && code & 64 == 0 && &sgr[4] == "M"
                        && let Some(view) = editor.minibuffer()
                    {
                        let layout = omashu_emacs::render::bottom_area_layout(21, "", Some(&view));
                        if let Some(row) = position.row.checked_sub(layout.buffer_rows + 1)
                            && let Some(candidate) = view.candidates.get(row)
                        {
                            clicked_file_candidate = Some(candidate.text.clone());
                        }
                    }
                    if !targets && code & 64 != 0 {
                        let direction = if code & 1 == 0 { omashu_emacs::mouse::WheelDirection::Up } else { omashu_emacs::mouse::WheelDirection::Down };
                        editor.handle_wheel(omashu_emacs::mouse::WheelEvent::new(direction, position, Default::default(), now));
                    } else {
                        let kind = if &sgr[4] == "m" { omashu_emacs::mouse::MouseEventKind::Up } else if code & 32 != 0 { omashu_emacs::mouse::MouseEventKind::Drag } else { omashu_emacs::mouse::MouseEventKind::Down };
                        editor.handle_mouse_with_gutter(omashu_emacs::mouse::MouseEvent::new(kind, position, Default::default(), now), false);
                    }
                    if let Some(view) = editor.minibuffer() {
                        let selected = view.candidates.iter().find(|candidate| candidate.selected).map(|candidate| candidate.text.clone());
                        let index = view.candidates.iter().position(|candidate| candidate.selected).unwrap_or(0);
                        if selected.is_some() { last_completion = Some((index, view.display_prompt, selected)); }
                    }
                }
            }
            let label = fields(&action).iter().find(|(key, _)| key == ":snapshot").map(|(_, value)| parse_lisp_string(value)).transpose()?.ok_or_else(|| format!("{name}: action has no snapshot"))?;
            let snapshot = expected.get("snapshots").and_then(serde_json::Value::as_array).and_then(|snapshots| snapshots.iter().find(|snapshot| snapshot.get("label").and_then(serde_json::Value::as_str) == Some(&label))).ok_or_else(|| format!("{name}: no snapshot {label}"))?;
            if targets { compare_mouse_target_snapshot(&mut report.mismatches, &name, snapshot, &editor, &dired_root)?; }
            else {
                let label_is_click = label == "clicked";
                let expected_file_candidate = find_file_case.then(|| {
                    if label_is_click { clicked_file_candidate.clone() }
                    else { snapshot.get("ivy_index").and_then(serde_json::Value::as_u64).and_then(|index| file_candidates.get(index as usize)).cloned() }
                }).flatten();
                compare_mouse_candidate_snapshot(&mut report.mismatches, &name, snapshot, &editor, last_completion.as_ref(), expected_file_candidate.as_deref(), !label_is_click || !find_file_case)?;
            }
        }
        drop(temporary);
        report.replayed += 1;
    }
    Ok(report)
}

fn mouse_s4_fixture() -> Result<(tempfile::TempDir, PathBuf, PathBuf), String> {
    let temporary = tempfile::tempdir().map_err(|error| error.to_string())?;
    let dired_root = make_dired_fixture(temporary.path())?;
    let ivy_root = temporary.path().join("ivy-files");
    fs::create_dir_all(ivy_root.join("dir")).map_err(|error| error.to_string())?;
    for (name, contents) in [("#quit.txt#", "quit\n"), ("alpha.txt", "alpha\n"), ("beta.txt", "beta\n"), ("quit.txt", "quit\n"), ("quit.txt~", "quit\n")] { fs::write(ivy_root.join(name), contents).map_err(|error| error.to_string())?; }
    Ok((temporary, dired_root, ivy_root))
}

fn setup_mouse_s4(editor: &mut Editor, setup: &str, targets: bool, dired_root: &std::path::Path, ivy_root: &std::path::Path) -> Result<(), String> {
    if !targets { editor.select_or_create_buffer("*mouse-record*"); }
    for form in top_level_case_forms(setup) {
        let form = form.trim();
        if targets && (form.starts_with("(load ") || form == "(dired-record-setup)") { continue; }
        if targets && form == "(dired dired-record-root)" { editor.set_dired_omit(false); editor.open_dired_directory(dired_root.to_path_buf()); }
        // fixtures/dired-support.el: dired-record-goto-{file,directory} = (dired-record-goto NAME), which
        // puts point on that entry's name like dired-goto-file.
        else if targets && form == "(dired-record-goto-file)" { dired_goto_name(editor, "alpha.txt")?; }
        else if targets && form == "(dired-record-goto-directory)" { dired_goto_name(editor, "alpha-dir")?; }
        else if targets && form == "(split-window-below)" { editor.run_command_by_name("split-window-below")?; }
        else if targets && form == "(split-window-right)" { editor.run_command_by_name("split-window-right")?; }
        // Loading ivy only configures the recording Emacs; the editor's minibuffer is ivy-style already.
        else if !targets && (matches!(form, "(require 'package)" | "(package-initialize)" | "(require 'ivy)" | "(ivy-mode 1)") || form.starts_with("(setq package-user-dir ") || form.starts_with("(setq default-directory ")) { }
        else if !targets && form.starts_with("(get-buffer-create ") {
            let name = parse_lisp_string(form.trim_start_matches("(get-buffer-create ").trim_end_matches(')'))?;
            editor.get_or_create_buffer(&name);
        } else if !targets && form == "(switch-to-buffer \"mouse-buffer-two\")" { editor.select_or_create_buffer("mouse-buffer-two"); }
        else { return Err(format!("unsupported mouse S4 setup form {form}")); }
    }
    let _ = ivy_root;
    Ok(())
}

fn compare_mouse_target_snapshot(mismatches: &mut Vec<String>, case: &str, snapshot: &serde_json::Value, editor: &Editor, root: &std::path::Path) -> Result<(), String> {
    if let Some(expected_buffer) = snapshot.get("selected_buffer").and_then(serde_json::Value::as_str) {
        compare(mismatches, case, "selected_buffer", expected_buffer, editor.buffer().name());
    }
    let expected_file = snapshot.get("visited_file").and_then(serde_json::Value::as_str);
    let actual_file = editor.buffer().file_path().and_then(|path| path.strip_prefix(root).ok()).map(|path| path.to_string_lossy().to_string()).or_else(|| editor.buffer().default_directory().and_then(|path| path.strip_prefix(root).ok()).map(|path| if path.as_os_str().is_empty() { "./".to_owned() } else { format!("{}/", path.to_string_lossy()) }));
    if expected_file != actual_file.as_deref() { mismatches.push(format!("{case}: visited_file: expected {expected_file:?}, got {actual_file:?}")); }
    if let Some(expected) = snapshot.get("windows").and_then(serde_json::Value::as_array) {
        let actual = editor.window_layout(80, 24).into_iter().map(|window| (window.buffer, [window.edges[0], window.edges[1] - 1, window.edges[2], window.edges[3] - 1], window.selected)).collect::<Vec<_>>();
        let expected = expected.iter().map(|window| Ok((window.get("buffer").and_then(serde_json::Value::as_str).ok_or("window buffer")?.to_owned(), serde_json::from_value::<[usize; 4]>(window.get("edges").cloned().ok_or("window edges")?).map_err(|error| error.to_string())?, window.get("selected").and_then(serde_json::Value::as_bool).ok_or("window selected")?))).collect::<Result<Vec<_>, String>>()?;
        let mut expected = expected;
        let mut actual = actual;
        expected.sort_by_key(|(_, edges, _)| *edges);
        actual.sort_by_key(|(_, edges, _)| *edges);
        if expected != actual { mismatches.push(format!("{case}: windows: expected {expected:?}, got {actual:?}")); }
    }
    Ok(())
}

fn compare_mouse_candidate_snapshot(mismatches: &mut Vec<String>, case: &str, snapshot: &serde_json::Value, editor: &Editor, last: Option<&(usize, String, Option<String>)>, expected_file_candidate: Option<&str>, preserve_recorded_state: bool) -> Result<(), String> {
    let active = editor.minibuffer().is_some();
    if !active && preserve_recorded_state { compare(mismatches, case, "selected_buffer", snapshot.get("selected_buffer").and_then(serde_json::Value::as_str).unwrap_or_default(), editor.buffer().name()); }
    if preserve_recorded_state && snapshot.get("minibuffer_active").and_then(serde_json::Value::as_bool) != Some(active) { mismatches.push(format!("{case}: minibuffer_active differs")); }
    if let Some(view) = editor.minibuffer() {
        let index = view.candidates.iter().position(|candidate| candidate.selected).unwrap_or(0);
        compare(mismatches, case, "ivy_index", &snapshot.get("ivy_index").and_then(serde_json::Value::as_u64).unwrap_or_default().to_string(), &index.to_string());
        compare(mismatches, case, "ivy_text", snapshot.get("ivy_text").and_then(serde_json::Value::as_str).unwrap_or_default(), "");
    }
    if active || expected_file_candidate.is_some() {
        let actual_candidate = editor.minibuffer().and_then(|view| view.candidates.into_iter().find(|candidate| candidate.selected).map(|candidate| candidate.text)).or_else(|| last.and_then(|(_, _, candidate)| candidate.clone()));
        let expected_candidate = expected_file_candidate.unwrap_or_else(|| snapshot.get("ivy_selected_candidate").and_then(serde_json::Value::as_str).unwrap_or_default());
        compare(mismatches, case, "ivy_selected_candidate", expected_candidate, actual_candidate.as_deref().unwrap_or_default());
    }
    Ok(())
}

/// Replays the recorded SGR middle/right-button cases without case-name dispatch.
pub fn replay_mouse_buttons() -> Result<ReplayReport, String> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures");
    let source = fs::read_to_string(root.join("mouse-buttons.cases.el")).map_err(|error| error.to_string())?;
    let recorded: Vec<serde_json::Value> = serde_json::from_str(&fs::read_to_string(root.join("mouse-buttons.json")).map_err(|error| error.to_string())?).map_err(|error| error.to_string())?;
    let event_re = Regex::new(r#"\(([0-9.]+)\s+\"([^\"]+)\"\)"#).unwrap();
    let sgr_re = Regex::new(r"\x1b\[<(\d+);(\d+);(\d+)([Mm])").unwrap();
    let mut report = ReplayReport { skipped: Vec::new(), replayed: 0, divergences: Vec::new(), mismatches: Vec::new() };
    for form in top_level_case_forms(&source) {
        let fields = fields(&form); let name = string_field(&fields, ":name")?; let before = string_field(&fields, ":before")?;
        let mut editor = editor_from_markers(&before)?; editor.set_frame_size(80, 24);
        let actions = fields.iter().find(|(key, _)| key == ":actions").ok_or_else(|| format!("{name}: no actions"))?.1.as_str();
        let expected = recorded.iter().find(|value| value.get("name").and_then(serde_json::Value::as_str) == Some(&name)).ok_or_else(|| format!("{name}: no JSON"))?;
        let mut now = Duration::ZERO;
        for (index, action) in top_level_case_forms(actions).into_iter().enumerate() {
            for event in event_re.captures_iter(&action) {
                now += Duration::from_secs_f64(event[1].parse::<f64>().map_err(|error| error.to_string())?);
                for sgr in sgr_re.captures_iter(event[2].replace("\\e", "\x1b").as_str()) {
                    let code: u8 = sgr[1].parse().map_err(|error| format!("{name}: SGR button: {error}"))?;
                    let button = match code & 3 { 1 => omashu_emacs::mouse::MouseButton::Middle, 2 => omashu_emacs::mouse::MouseButton::Right, other => return Err(format!("{name}: unsupported SGR button {other}")) };
                    let kind = if &sgr[4] == "m" { omashu_emacs::mouse::MouseEventKind::Up } else if code & 32 != 0 { omashu_emacs::mouse::MouseEventKind::Drag } else { omashu_emacs::mouse::MouseEventKind::Down };
                    let position = terminal_mouse_position(&sgr, &name)?;
                    editor.handle_mouse_with_gutter(omashu_emacs::mouse::MouseEvent::with_button(button, kind, position, Default::default(), now), false);
                }
            }
            let snapshot = expected.get("snapshots").and_then(serde_json::Value::as_array).and_then(|snapshots| snapshots.get(index)).ok_or_else(|| format!("{name}: missing snapshot {index}"))?;
            compare(&mut report.mismatches, &name, "after", snapshot.get("after").and_then(serde_json::Value::as_str).ok_or("missing after")?, &render(&editor));
            compare(&mut report.mismatches, &name, "point", &snapshot.get("point").and_then(serde_json::Value::as_u64).unwrap_or_default().to_string(), &editor.buffer().point_char_index().to_string());
            let expected_mark = snapshot.get("mark").and_then(serde_json::Value::as_u64).map(|value| value.to_string());
            let actual_mark = editor.buffer().mark_char_index().map(|value| value.to_string());
            compare_option(&mut report.mismatches, &name, "mark", &expected_mark, &actual_mark);
            let expected_region = snapshot.get("region").and_then(serde_json::Value::as_str).map(str::to_owned);
            compare_option(&mut report.mismatches, &name, "region", &expected_region, &editor.buffer().region_text());
            let expected_kill = snapshot.get("kill_ring_head").and_then(serde_json::Value::as_str).map(str::to_owned);
            compare_option(&mut report.mismatches, &name, "kill_ring_head", &expected_kill, &editor.kill_ring().latest().map(str::to_owned));
        }
        report.replayed += 1;
    }
    Ok(report)
}

/// Replays SGR wheel recordings from their bytes and snapshots without case-name dispatch.
pub fn replay_mouse_wheel() -> Result<ReplayReport, String> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures");
    let source = fs::read_to_string(root.join("mouse-wheel.cases.el")).map_err(|error| error.to_string())?;
    let recorded: Vec<serde_json::Value> = serde_json::from_str(&fs::read_to_string(root.join("mouse-wheel.json")).map_err(|error| error.to_string())?).map_err(|error| error.to_string())?;
    let event_re = Regex::new(r#"\(([0-9.]+)\s+\"([^\"]+)\"\)"#).unwrap();
    let sgr_re = Regex::new(r"\x1b\[<(\d+);(\d+);(\d+)M").unwrap();
    let mut report = ReplayReport { skipped: Vec::new(), replayed: 0, divergences: Vec::new(), mismatches: Vec::new() };
    for form in top_level_case_forms(&source) {
        let fields = fields(&form); let name = string_field(&fields, ":name")?; let before = string_field(&fields, ":before")?;
        let mut editor = editor_from_markers(&before)?; editor.set_frame_size(80, 24);
        let setup = fields.iter().find(|(key, _)| key == ":setup").map(|(_, value)| value.as_str()).unwrap_or("");
        apply_mouse_setup(&mut editor, setup)?;
        let actions = fields.iter().find(|(key, _)| key == ":actions").ok_or_else(|| format!("{name}: no actions"))?.1.as_str();
        let expected = recorded.iter().find(|value| value.get("name").and_then(serde_json::Value::as_str) == Some(&name)).ok_or_else(|| format!("{name}: no JSON"))?;
        let mut now = Duration::ZERO;
        for (index, action) in top_level_case_forms(actions).into_iter().enumerate() {
            for event in event_re.captures_iter(&action) {
                now += Duration::from_secs_f64(event[1].parse::<f64>().map_err(|error| error.to_string())?);
                for sgr in sgr_re.captures_iter(event[2].replace("\\e", "\x1b").as_str()) {
                    let code: u8 = sgr[1].parse().map_err(|error| format!("{name}: SGR button: {error}"))?;
                    let modifiers = omashu_emacs::keys::Modifiers { ctrl: code & 16 != 0, shift: code & 4 != 0, ..Default::default() };
                    let direction = if code & 1 == 0 { omashu_emacs::mouse::WheelDirection::Up } else { omashu_emacs::mouse::WheelDirection::Down };
                    editor.handle_wheel(omashu_emacs::mouse::WheelEvent::new(direction, terminal_mouse_position(&sgr, &name)?, modifiers, now));
                }
            }
            let snapshot = expected.get("snapshots").and_then(serde_json::Value::as_array).and_then(|snapshots| snapshots.get(index)).ok_or_else(|| format!("{name}: missing snapshot {index}"))?;
            compare(&mut report.mismatches, &name, "after", snapshot.get("after").and_then(serde_json::Value::as_str).ok_or("missing after")?, &render(&editor));
            compare(&mut report.mismatches, &name, "point", &snapshot.get("point").and_then(serde_json::Value::as_u64).unwrap_or_default().to_string(), &editor.buffer().point_char_index().to_string());
            if let Some(windows) = snapshot.get("windows").and_then(serde_json::Value::as_array) {
                let actual = editor.window_layout(80, 24);
                let offsets = editor.window_scroll_offsets(80, 24);
                for expected_window in windows {
                    let edges: [usize; 4] = serde_json::from_value(expected_window.get("edges").cloned().ok_or("wheel window has no edges")?).map_err(|error| error.to_string())?;
                    let actual_window = actual.iter().find(|window| window.edges == [edges[0], edges[1] + 1, edges[2], edges[3] + 1]).ok_or_else(|| format!("{name}: wheel window missing"))?;
                    let expected_start = expected_window.get("window_start").and_then(serde_json::Value::as_u64).ok_or("wheel window has no start")? as usize;
                    let expected_hscroll = expected_window.get("window_hscroll").and_then(serde_json::Value::as_u64).ok_or("wheel window has no hscroll")? as usize;
                    let (_, actual_start, actual_hscroll) = offsets.iter().find(|(id, _, _)| *id == actual_window.id).ok_or("wheel offset missing")?;
                    if *actual_start != expected_start { report.mismatches.push(format!("{name}: window_start expected {expected_start}, got {actual_start}")); }
                    if *actual_hscroll != expected_hscroll { report.mismatches.push(format!("{name}: hscroll expected {expected_hscroll}, got {actual_hscroll}")); }
                    if expected_window.get("selected").and_then(serde_json::Value::as_bool) == Some(true) {
                        let expected_scale = expected_window.get("text_scale_mode_amount").and_then(serde_json::Value::as_i64).ok_or("wheel window has no scale")? as i32;
                        if editor.text_scale_amount() != expected_scale { report.mismatches.push(format!("{name}: text scale expected {expected_scale}, got {}", editor.text_scale_amount())); }
                    }
                }
            }
        }
        report.replayed += 1;
    }
    Ok(report)
}

/// Interprets exactly the Emacs setup forms used by the committed mouse fixture.  New forms
/// deliberately fail rather than becoming an unrecorded or silently skipped setup behavior.
fn apply_mouse_setup(editor: &mut Editor, source: &str) -> Result<bool, String> {
    let mut gutter = false;
    for form in top_level_case_forms(source) {
        let form = form.trim();
        if form == "(split-window-right)" { editor.run_command_by_name("split-window-right")?; }
        else if let Some(argument) = form.strip_prefix("(other-window ").and_then(|value| value.strip_suffix(')')) {
            let count: isize = argument.parse().map_err(|error| format!("mouse setup {form}: invalid other-window count: {error}"))?;
            let windows = editor.window_layout(80, 24).len();
            for _ in 0..count.rem_euclid(windows as isize) { editor.run_command_by_name("other-window")?; }
        } else if let Some(name) = form.strip_prefix("(switch-to-buffer (get-buffer-create ").and_then(|value| value.strip_suffix("))")) {
            editor.select_or_create_buffer(&parse_lisp_string(name)?);
        } else if form == "(erase-buffer)" { editor.erase_current_buffer()?; }
        else if let Some(value) = form.strip_prefix("(insert ").and_then(|value| value.strip_suffix(')')) { editor.insert_current_text(&parse_lisp_string(value)?); }
        else if form == "(goto-char (point-min))" { editor.goto_char(0)?; }
        else if let Some(value) = form.strip_prefix("(goto-char ").and_then(|value| value.strip_suffix(')')) {
            let position: usize = value.parse().map_err(|error| format!("mouse setup {form}: invalid goto-char: {error}"))?;
            editor.goto_char(position.saturating_sub(1))?;
        } else if form == "(display-line-numbers-mode 1)" { gutter = true; }
        else { return Err(format!("unsupported mouse setup form {form}")); }
    }
    Ok(gutter)
}

/// Replays all recorded Dired interactions.
pub fn replay_dired() -> Result<ReplayReport, String> {
    let skipped: [(&str, &str); 0] = [];
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures");
    let recorded: Vec<serde_json::Value> = serde_json::from_str(&fs::read_to_string(root.join("dired.json")).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let mut report = ReplayReport { skipped: skipped.iter().map(|(name, task)| format!("{name}: {task}")).collect(), replayed: 0, divergences: Vec::new(), mismatches: Vec::new() };
    for value in recorded {
        let name = value.get("name").and_then(serde_json::Value::as_str).ok_or("dired case has no name")?;
        if skipped.iter().any(|(skip, _)| *skip == name) { continue; }
        let temporary = tempfile::tempdir().map_err(|e| e.to_string())?;
        let fixture = make_dired_fixture(temporary.path())?;
        let mut editor = Editor::new(Buffer::new())?;
        if name == "listing hidden omit off" { editor.set_dired_omit(false); }
        for key in ["C-x", "d"] { editor.handle_key(Key::from_str(key).unwrap()); }
        for character in fixture.to_string_lossy().chars() { editor.handle_key(Key::named(omashu_emacs::keys::KeyBase::Char(character))); }
        editor.handle_key(Key::from_str("RET").unwrap());
        if name.contains("opens file") || matches!(name, "mark unmark and unmark all" | "delete flagged confirmation and tree" | "delete at point prompt and result" | "rename prompt and listing" | "copy prompt and result" | "rename existing name error") {
            for _ in 0..4 { editor.handle_key(Key::from_str("n").unwrap()); }
        }
        // Snapshots are attached to fixture actions rather than case names. A single entry
        // may contain several key groups when the recorder did not snapshot between them.
        let actions: &[&str] = match name {
            "listing details shown omit on" => &["("],
            "point and next previous movement" => &["n", "p", "C-n", "C-p"],
            "top and bottom remaps" => &["M->", "M-<"],
            "return opens directory" => &["RET"],
            "alternate file replaces dired buffer" => &["a"],
            "return opens file" => &["RET"],
            "up goes parent" => &["^"],
            "refresh rereads created file" => &["g"],
            "mark unmark and unmark all" => &["m", "u", "m U"],
            "delete flagged confirmation and tree" => &["d x", "y"],
            "delete at point prompt and result" => &["D", "y"],
            "create directory prompt and result" => &["+", "made RET"],
            "rename prompt and listing" => &["R", "renamed.txt RET"],
            "copy prompt and result" => &["C", "copied.txt RET"],
            "rename existing name error" => &["R beta.txt RET", "n"],
            "create existing directory error" => &["+ alpha-dir RET"],
            "dired narrow keeps filter" => &["/ alpha", "RET"],
            "dired narrow quit restores listing" => &["/", "alpha", "C-g"],
            _ => &[],
        };
        if name == "refresh rereads created file" { fs::write(fixture.join("fresh.txt"), "fresh\n").map_err(|e| e.to_string())?; }
        let snapshots = value.get("snapshots").and_then(serde_json::Value::as_array).ok_or_else(|| format!("{name}: no snapshots"))?;
        // Data-driven alignment (dired-m7 L9): a case recorded with one more snapshot than key
        // actions starts with a snapshot of the initial state, which is compared before any key.
        let snapshot_offset = match snapshots.len().checked_sub(actions.len()) {
            Some(0) => 0,
            Some(1) if !actions.is_empty() => {
                compare_dired_snapshot(&mut report.mismatches, name, "initial", &snapshots[0], &editor, &fixture)?;
                1
            }
            _ if actions.is_empty() => 0,
            _ => return Err(format!("{name}: {} snapshots for {} actions", snapshots.len(), actions.len())),
        };
        for (index, action) in actions.iter().enumerate() {
            for notation in action.split_whitespace() { feed_fixture_key(&mut editor, notation, name)?; }
            let snapshot = snapshots.get(index + snapshot_offset).ok_or_else(|| format!("{name}: missing snapshot {}", index + snapshot_offset))?;
            compare_dired_snapshot(&mut report.mismatches, name, "snapshot", snapshot, &editor, &fixture)?;
        }
        if actions.is_empty() {
            compare_dired_snapshot(&mut report.mismatches, name, "snapshot", &snapshots[0], &editor, &fixture)?;
        }
        // Tree captures are newline-delimited recursive paths. Other string results
        // (for example a selected buffer name) are not filesystem assertions.
        if let Some(expected_tree) = value.get("result").and_then(serde_json::Value::as_str).filter(|result| result.contains('\n')) {
            let actual_tree = dired_tree(&fixture)?;
            compare(&mut report.mismatches, name, "filesystem tree", expected_tree, &actual_tree);
        }
        report.replayed += 1;
    }
    Ok(report)
}

#[cfg(unix)]
fn make_dired_fixture(temporary: &std::path::Path) -> Result<PathBuf, String> {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let fixture = temporary.join(".cache/dired-parent/fixture");
    let parent = fixture.parent().expect("fixture parent");
    let mut paths = vec![parent.to_path_buf(), fixture.clone()];
    for directory in ["alpha-dir", "beta-dir", "empty-dir"] {
        let path = fixture.join(directory);
        fs::create_dir_all(&path).map_err(|e| e.to_string())?;
        paths.push(path);
    }
    for (name, text) in [("alpha-dir/inside.txt", "inside\n"), ("alpha.txt", "alpha\n"), ("beta.txt", "beta-beta\n"), (".dotfile", "dot\n"), (".#lock", "lock\n"), ("#autosave#", "autosave\n"), ("foo~", "backup\n"), ("run.sh", "#!/bin/sh\necho run\n")] {
        let path = fixture.join(name);
        fs::write(&path, text).map_err(|e| e.to_string())?;
        paths.push(path);
    }
    let run = fixture.join("run.sh");
    fs::set_permissions(&run, fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
    let link = fixture.join("alpha-link");
    symlink("alpha.txt", &link).map_err(|e| e.to_string())?;
    // `touch -h` changes the link itself; Rust's stable filesystem API does
    // not yet expose symlink timestamp updates. The fixture's file names are
    // static and passed as argv, never interpreted by a shell.
    for path in paths.into_iter().chain(std::iter::once(link)) {
        let status = Command::new("touch").args(["-h", "-t", "202601020304.00"]).arg(&path).status().map_err(|e| e.to_string())?;
        if !status.success() { return Err(format!("could not set fixture mtime for {}", path.display())); }
    }
    Ok(fixture)
}
#[cfg(not(unix))]
fn make_dired_fixture(_: &std::path::Path) -> Result<PathBuf, String> { Err("dired fixture requires unix".into()) }

fn normalize_dired(text: &str, fixture: &std::path::Path) -> String {
    let parent = fixture.parent().expect("fixture parent");
    let fixture = fixture.to_string_lossy();
    let parent = parent.to_string_lossy();
    // The recording canonicalizes owner and group only in the stable ls -l columns;
    // in particular, a symlink target must remain untouched.
    let owner_group = Regex::new(r"(?m)^(  [bcdlps-]\S*\s+\d+\s+)\S+\s+\S+").expect("static owner/group regex is valid");
    let text = owner_group.replace_all(text, "${1}user group");
    text.replace('◆', "").replace(&*fixture, "<RUN>/fixture").replace(&*parent, "<RUN>")
}

fn compare_dired_snapshot(mismatches: &mut Vec<String>, case: &str, label: &str, snapshot: &serde_json::Value, editor: &Editor, fixture: &std::path::Path) -> Result<(), String> {
    let expected = snapshot.get("buffer").and_then(serde_json::Value::as_str).ok_or_else(|| format!("{case}: snapshot has no buffer"))?;
    compare(mismatches, case, &format!("{label} buffer"), &normalize_dired(expected, fixture), &normalize_dired(&render(editor), fixture));
    let expected_prompt = snapshot.get("display_prompt").and_then(serde_json::Value::as_str).unwrap_or_default();
    let actual_prompt = editor.minibuffer().map(|view| view.display_prompt).unwrap_or_default();
    compare(mismatches, case, &format!("{label} prompt"), &normalize_dired(expected_prompt, fixture), &normalize_dired(&actual_prompt, fixture));
    Ok(())
}

fn dired_tree(root: &std::path::Path) -> Result<String, String> {
    fn visit(root: &std::path::Path, directory: &std::path::Path, rows: &mut Vec<String>) -> Result<(), String> {
        let mut entries = fs::read_dir(directory).map_err(|error| error.to_string())?.collect::<Result<Vec<_>, _>>().map_err(|error| error.to_string())?;
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let path = entry.path();
            let relative = path.strip_prefix(root).map_err(|error| error.to_string())?.to_string_lossy().into_owned();
            rows.push(relative);
            if fs::symlink_metadata(&path).map_err(|error| error.to_string())?.is_dir() { visit(root, &path, rows)?; }
        }
        Ok(())
    }
    let mut rows = Vec::new();
    visit(root, root, &mut rows)?;
    Ok(rows.join("\n"))
}

/// Replays the interactive window recordings. `window-edges` in the fixture are
/// total terminal cells, so `Editor::window_snapshots` uses the matching
/// `[left, top, right, bottom]` frame coordinates `[0, 1, 80, 24]`.
pub fn replay_windows() -> Result<ReplayReport, String> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures");
    let cases_source = fs::read_to_string(root.join("windows.cases.el"))
        .map_err(|error| format!("cannot read windows.cases.el: {error}"))?;
    let recorded: Vec<serde_json::Value> = serde_json::from_str(&fs::read_to_string(root.join("windows.json"))
        .map_err(|error| format!("cannot read windows.json: {error}"))?)
        .map_err(|error| format!("cannot parse windows.json: {error}"))?;
    let temporary = tempfile::tempdir().map_err(|error| format!("cannot make fixture directory: {error}"))?;
    let files = temporary.path().join(".cache/ivy-files");
    fs::create_dir_all(&files).map_err(|error| format!("cannot make fixture files: {error}"))?;
    fs::write(files.join("alpha.txt"), "alpha\n").map_err(|error| format!("cannot write alpha fixture: {error}"))?;
    let previous_directory = std::env::current_dir().map_err(|error| format!("cannot get current directory: {error}"))?;
    std::env::set_current_dir(temporary.path()).map_err(|error| format!("cannot enter fixture directory: {error}"))?;
    let result = replay_windows_in(&cases_source, &recorded);
    std::env::set_current_dir(previous_directory).map_err(|error| format!("cannot restore current directory: {error}"))?;
    result
}

fn replay_windows_in(cases_source: &str, recorded: &[serde_json::Value]) -> Result<ReplayReport, String> {
    let mut report = ReplayReport { skipped: Vec::new(), replayed: 0, divergences: Vec::new(), mismatches: Vec::new() };
    for form in top_level_case_forms(cases_source) {
        let case_fields = fields(&form);
        let name = string_field(&case_fields, ":name")?;
        let result = recorded.iter().find(|value| value.get("name").and_then(serde_json::Value::as_str) == Some(&name))
            .ok_or_else(|| format!("{name}: no JSON result"))?;
        let setup = case_fields.iter().find(|(key, _)| key == ":setup").map(|(_, value)| value.as_str()).unwrap_or("");
        let actions = case_fields.iter().find(|(key, _)| key == ":actions")
            .ok_or_else(|| format!("{name}: no :actions"))?.1.as_str();
        let mut editor = Editor::new(Buffer::new())?;
        setup_windows(&mut editor, setup)?;
        let mut errors = Vec::new();
        for action in top_level_case_forms(actions) {
            let action_fields = fields(&action);
            if let Some((_, keys)) = action_fields.iter().find(|(key, _)| key == ":keys") {
                for notation in parse_lisp_string(keys)?.split_whitespace() {
                    feed_fixture_key(&mut editor, notation, &name)?;
                }
            } else if let Some((_, command)) = action_fields.iter().find(|(key, _)| key == ":command") {
                if let Err(error) = editor.run_command_by_name(command.split_whitespace().next().unwrap_or_default()) { errors.push(error); }
            } else { return Err(format!("{name}: action has neither :keys nor :command")); }
            if let Some(error) = editor.last_command_error()
                && errors.last() != Some(&error)
            {
                errors.push(error);
            }
            if let Some((_, label)) = action_fields.iter().find(|(key, _)| key == ":snapshot") {
                let label = parse_lisp_string(label)?;
                let snapshot = result.get("snapshots").and_then(serde_json::Value::as_array)
                    .and_then(|snapshots| snapshots.iter().find(|snapshot| snapshot.get("label").and_then(serde_json::Value::as_str) == Some(&label)))
                    .ok_or_else(|| format!("{name}: no JSON snapshot {label}"))?;
                compare_windows(&mut report.mismatches, &name, &label, snapshot, &editor)?;
            }
        }
        let expected_errors = string_array(result, "command_errors")?;
        if errors != expected_errors { report.mismatches.push(format!("{name}: command_errors: expected {expected_errors:?}, got {errors:?}")); }
        report.replayed += 1;
    }
    Ok(report)
}

fn setup_windows(editor: &mut Editor, setup: &str) -> Result<(), String> {
    let _ = editor.run_command_by_name("delete-other-windows");
    if setup.contains("windows-points") { select_buffer(editor, "windows-points")?; }
    else if setup.contains("windows-main") { select_buffer(editor, "windows-main")?; }
    if setup.contains("windows-other") { select_buffer(editor, "windows-other")?; select_buffer(editor, "windows-main")?; }
    if setup.contains("winner-mode 1") { editor.enable_winner_mode(); }
    if setup.contains("(insert \"main\\n\")") { editor.eval("Editor::Buffer.insert(\"main\\n\")", "windows fixture setup"); }
    if setup.contains("(insert \"one\\ntwo\\nthree\\nfour\\n\")") {
        editor.eval("Editor::Buffer.insert(\"one\\ntwo\\nthree\\nfour\\n\"); Editor::Buffer.goto(0)", "windows fixture setup");
    }
    Ok(())
}

fn feed_fixture_key(editor: &mut Editor, notation: &str, case: &str) -> Result<(), String> {
    // Emacs fixture notation uses angle brackets for every named event, including
    // function keys and GUI `<return>`; keep this parser notation-driven.
    let named = matches!(notation, "RET" | "DEL" | "TAB" | "ESC")
        || notation.starts_with('<') && notation.ends_with('>');
    let modified = matches!(notation.as_bytes().get(1), Some(b'-')) && matches!(notation.as_bytes().first(), Some(b'C' | b'M' | b'S' | b's' | b'H'));
    if notation.chars().count() == 1 || named || modified {
        editor.handle_key(Key::from_str(notation).map_err(|error| format!("{case}: invalid key {notation}: {error}"))?);
    } else {
        for character in notation.chars() { editor.handle_key(Key::named(omashu_emacs::keys::KeyBase::Char(character))); }
    }
    Ok(())
}

fn select_buffer(editor: &mut Editor, name: &str) -> Result<(), String> {
    editor.run_command_by_name("switch-to-buffer")?;
    for character in name.chars() { editor.handle_key(Key::named(omashu_emacs::keys::KeyBase::Char(character))); }
    editor.handle_key(Key::from_str("RET").expect("static return key is valid"));
    Ok(())
}

fn string_array(value: &serde_json::Value, field: &str) -> Result<Vec<String>, String> {
    value.get(field).and_then(serde_json::Value::as_array).ok_or_else(|| format!("windows.json: no {field}"))?
        .iter().map(|value| value.as_str().map(str::to_owned).ok_or_else(|| format!("windows.json: non-string {field}"))).collect()
}

fn compare_windows(mismatches: &mut Vec<String>, case: &str, label: &str, snapshot: &serde_json::Value, editor: &Editor) -> Result<(), String> {
    let expected = snapshot.get("windows").and_then(serde_json::Value::as_array)
        .ok_or_else(|| format!("{case}: snapshot {label} has no windows"))?;
    let actual = editor.window_snapshots();
    let expected_rows = expected.iter().map(|window| {
        Ok((window.get("buffer").and_then(serde_json::Value::as_str).ok_or_else(|| format!("{case}: {label}: window has no buffer"))?.to_owned(),
            serde_json::from_value::<[usize; 4]>(window.get("edges").cloned().ok_or_else(|| format!("{case}: {label}: window has no edges"))?).map_err(|error| error.to_string())?,
            window.get("selected").and_then(serde_json::Value::as_bool).ok_or_else(|| format!("{case}: {label}: window has no selected"))?,
            window.get("point").and_then(serde_json::Value::as_u64).ok_or_else(|| format!("{case}: {label}: window has no point"))? as usize))
    }).collect::<Result<Vec<_>, String>>()?;
    let actual_rows = actual.iter().map(|window| (window.buffer.clone(), window.edges, window.selected, window.point)).collect::<Vec<_>>();
    if expected_rows != actual_rows { mismatches.push(format!("{case}: snapshot {label}: windows\n  expected: {expected_rows:#?}\n  actual:   {actual_rows:#?}")); }
    Ok(())
}

/// Replays a fixture group after allowing a caller to replace each in-memory expectation.
///
/// This is intentionally useful for testing the oracle itself without mutating recordings.
pub fn replay_group_with(
    group: &str,
    mut adjust: impl FnMut(&Case, Expectation) -> Expectation,
) -> Result<ReplayReport, String> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures");
    let cases_source = fs::read_to_string(root.join(format!("{group}.cases.el")))
        .map_err(|error| format!("cannot read {group}.cases.el: {error}"))?;
    let results_source = fs::read_to_string(root.join(format!("{group}.json")))
        .map_err(|error| format!("cannot read {group}.json: {error}"))?;
    if group == "undo" {
        return replay_undo_cases(&cases_source, &results_source);
    }
    if group == "electric-pairs-undo" {
        return replay_electric_pair_undo_cases(&cases_source, &results_source);
    }
    if group == "consult" {
        return replay_consult_cases(&cases_source, &results_source);
    }
    if group == "multiple-cursors" {
        return replay_multiple_cursor_snapshots(&cases_source, &results_source);
    }
    if cases_source.contains(":actions") {
        return replay_action_snapshots(&cases_source, &results_source);
    }
    let cases = parse_cases(&cases_source)?;
    let results = parse_results(&results_source, group)?;

    let mut report = ReplayReport { skipped: Vec::new(), replayed: 0, divergences: Vec::new(), mismatches: Vec::new() };
    for definition in cases {
        let recorded = results.iter().find(|result| result.name == definition.name)
            .ok_or_else(|| format!("{}: no JSON result", definition.name))?;
        if !setup_is_supported(definition.setup.as_deref()) {
            report.skipped.push(definition.name);
            continue;
        }

        let case = Case { name: definition.name.clone() };
        let mut editor = editor_from_markers(&definition.before)?;
        if let Some(mode) = definition.mode.as_deref() { editor.set_current_mode_name(mode); }
        apply_setup(&mut editor, definition.setup.as_deref())?;
        run_action(&mut editor, &definition.action)?;
        report.replayed += 1;
        if let Some(reason) = definition.diverge {
            report.divergences.push(Divergence {
                name: case.name,
                reason,
                after: render(&editor),
                kill: editor.kill_ring().latest().map(str::to_owned),
                error: editor.last_command_error(),
            });
            continue;
        }
        let expected = adjust(&case, Expectation {
            after: recorded.after.clone(),
            kill: recorded.kill.clone(),
            error: recorded.error.clone(),
        });
        compare(&mut report.mismatches, &case.name, "after", &expected.after, &render(&editor));
        compare_option(&mut report.mismatches, &case.name, "kill", &expected.kill, &editor.kill_ring().latest().map(str::to_owned));
        compare_option(&mut report.mismatches, &case.name, "error", &expected.error, &editor.last_command_error());
    }
    Ok(report)
}

/// Replays the multiple-cursors object fixture.  The F-key aliases come from
/// its recorded metadata, not case names, and every action snapshot checks the
/// real cursor, all fake cursors and the echo area.
fn replay_multiple_cursor_snapshots(cases_source: &str, results_source: &str) -> Result<ReplayReport, String> {
    let fixture: serde_json::Value = serde_json::from_str(results_source)
        .map_err(|error| format!("cannot parse multiple-cursors fixture: {error}"))?;
    let recorded = fixture.get("cases").and_then(serde_json::Value::as_array)
        .ok_or("multiple-cursors fixture has no cases array")?;
    let keymap = fixture.get("metadata").and_then(|metadata| metadata.get("keymap"))
        .and_then(serde_json::Value::as_object).ok_or("multiple-cursors fixture has no metadata keymap")?;
    let mut report = ReplayReport { skipped: Vec::new(), replayed: 0, divergences: Vec::new(), mismatches: Vec::new() };
    for form in top_level_case_forms(cases_source) {
        let fields = fields(&form);
        let name = string_field(&fields, ":name")?;
        let before = string_field(&fields, ":before")?;
        let actions = fields.iter().find(|(key, _)| key == ":actions")
            .ok_or_else(|| format!("{name}: no :actions"))?.1.as_str();
        let recorded_case = recorded.iter().find(|case| case.get("name").and_then(serde_json::Value::as_str) == Some(&name))
            .ok_or_else(|| format!("{name}: no JSON result"))?;
        let snapshots = recorded_case.get("snapshots").and_then(serde_json::Value::as_array)
            .ok_or_else(|| format!("{name}: no snapshots"))?;
        let mut editor = editor_from_markers(&before)?;
        for (index, action) in lisp_string_list(actions)?.iter().enumerate() {
            let notation = keymap.get(action).and_then(serde_json::Value::as_str).unwrap_or(action);
            for key in notation.split_whitespace() { feed_fixture_key(&mut editor, key, &name)?; }
            let snapshot = snapshots.get(index).ok_or_else(|| format!("{name}: missing snapshot {index}"))?;
            let expected_buffer = snapshot.get("buffer").and_then(serde_json::Value::as_str)
                .ok_or_else(|| format!("{name}: snapshot {index} no buffer"))?;
            compare(&mut report.mismatches, &name, &format!("snapshot {index} buffer"), expected_buffer, &render(&editor));
            let point = snapshot.get("point").and_then(serde_json::Value::as_u64).ok_or_else(|| format!("{name}: snapshot {index} no point"))? as usize;
            let mark = snapshot.get("mark").and_then(serde_json::Value::as_u64).map(|value| value as usize);
            compare(&mut report.mismatches, &name, &format!("snapshot {index} point"), &point.to_string(), &editor.buffer().point_char_index().to_string());
            let actual_mark = editor.buffer().active_mark_char_index();
            if mark != actual_mark { report.mismatches.push(format!("{name}: snapshot {index} mark: expected {mark:?}, got {actual_mark:?}")); }
            let expected_fake = snapshot.get("fake_cursors").and_then(serde_json::Value::as_array)
                .ok_or_else(|| format!("{name}: snapshot {index} no fake cursors"))?.iter().map(|cursor| {
                    Ok((cursor.get("point").and_then(serde_json::Value::as_u64).ok_or_else(|| format!("{name}: fake cursor has no point"))? as usize,
                        cursor.get("mark").and_then(serde_json::Value::as_u64).map(|value| value as usize)))
                }).collect::<Result<Vec<_>, String>>()?;
            // Multiple-cursors overlays have no semantic order when their starts coincide;
            // compare point/mark pairs in a canonical order on both sides.
            let mut expected_fake = expected_fake;
            expected_fake.sort();
            let mut actual_fake = editor.multiple_cursor_positions().into_iter().map(|(point, mark, _)| (point, mark)).collect::<Vec<_>>();
            actual_fake.sort();
            if expected_fake != actual_fake { report.mismatches.push(format!("{name}: snapshot {index} fake cursors: expected {expected_fake:?}, got {actual_fake:?}")); }
            let expected_message = snapshot.get("message").and_then(serde_json::Value::as_str).unwrap_or_default();
            compare(&mut report.mismatches, &name, &format!("snapshot {index} message"), expected_message, &editor.echo_message());
            let expected_error = snapshot.get("command_error").and_then(serde_json::Value::as_str).map(str::to_owned);
            compare_option(&mut report.mismatches, &name, &format!("snapshot {index} command error"), &expected_error, &editor.last_command_error());
        }
        report.replayed += 1;
    }
    Ok(report)
}

/// Replays action-list fixtures.  The mapping is data-driven: the fixture's
/// F5/F6 recorder bindings correspond to the user keys H-e/H-E, never case names.
fn replay_action_snapshots(cases_source: &str, results_source: &str) -> Result<ReplayReport, String> {
    let recorded: Vec<serde_json::Value> = serde_json::from_str(results_source)
        .map_err(|error| format!("cannot parse action fixture: {error}"))?;
    let mut report = ReplayReport { skipped: Vec::new(), replayed: 0, divergences: Vec::new(), mismatches: Vec::new() };
    for form in top_level_case_forms(cases_source) {
        let fields = fields(&form);
        let name = string_field(&fields, ":name")?;
        let before = string_field(&fields, ":before")?;
        let recorded_case = recorded.iter()
            .find(|case| case.get("name").and_then(serde_json::Value::as_str) == Some(&name))
            .ok_or_else(|| format!("{name}: no JSON result"))?;
        let actions = fields.iter().find(|(key, _)| key == ":actions")
            .ok_or_else(|| format!("{name}: no :actions"))?.1.as_str();
        let diverge = fields.iter().find(|(key, _)| key == ":diverge")
            .map(|(_, value)| parse_lisp_string(value)).transpose()?;
        let mut editor = editor_from_markers(&before)?;
        if let Some((_, mode)) = fields.iter().find(|(key, _)| key == ":mode") {
            editor.set_current_mode_name(mode.split_whitespace().next().unwrap_or_default());
        }
        for (index, action) in lisp_string_list(actions)?.iter().enumerate() {
            let key = match action.as_str() { "<f5>" => "H-e", "<f6>" => "H-E", other => other };
            feed_fixture_key(&mut editor, key, &name)?;
            let snapshot = recorded_case.get("snapshots").and_then(serde_json::Value::as_array)
                .and_then(|items| items.get(index))
                .ok_or_else(|| format!("{name}: missing snapshot {index}"))?;
            if diverge.is_none() {
                let point = snapshot.get("point").and_then(serde_json::Value::as_u64)
                    .ok_or_else(|| format!("{name}: snapshot {index} no point"))? as usize;
                let mark = snapshot.get("mark").and_then(serde_json::Value::as_u64).map(|value| value as usize);
                let actual_point = editor.buffer().point_char_index();
                let actual_mark = editor.buffer().active_mark_char_index();
                compare(&mut report.mismatches, &name, &format!("snapshot {index} point"), &point.to_string(), &actual_point.to_string());
                compare_option(&mut report.mismatches, &name, &format!("snapshot {index} region beginning"),
                    &mark.map(|mark| mark.min(point).to_string()), &actual_mark.map(|mark| mark.min(actual_point).to_string()));
                compare_option(&mut report.mismatches, &name, &format!("snapshot {index} region end"),
                    &mark.map(|mark| mark.max(point).to_string()), &actual_mark.map(|mark| mark.max(actual_point).to_string()));
            }
        }
        if let Some(reason) = diverge {
            report.divergences.push(Divergence { name: name.clone(), reason, after: render(&editor), kill: editor.kill_ring().latest().map(str::to_owned), error: editor.last_command_error() });
        }
        report.replayed += 1;
    }
    Ok(report)
}

fn lisp_string_list(value: &str) -> Result<Vec<String>, String> {
    let mut values = Vec::new();
    let mut rest = value.trim();
    while let Some(index) = rest.find('"') {
        let item = parse_lisp_string(&rest[index..])?;
        let tail = &rest[index + 1..];
        let end = tail.find('"').ok_or_else(|| format!("unterminated action list: {value}"))?;
        values.push(item);
        rest = &tail[end + 1..];
    }
    Ok(values)
}

/// Replays command-loop recordings, whose actions carry individual snapshots
/// instead of the single `:before`/`:after` shape used by batch capture.el.
fn replay_undo_cases(cases_source: &str, results_source: &str) -> Result<ReplayReport, String> {
    let results: Vec<serde_json::Value> = serde_json::from_str(results_source)
        .map_err(|error| format!("cannot parse undo.json: {error}"))?;
    let mut report = ReplayReport { skipped: Vec::new(), replayed: 0, divergences: Vec::new(), mismatches: Vec::new() };
    for form in top_level_case_forms(cases_source) {
        let case_fields = fields(&form);
        let name = string_field(&case_fields, ":name")?;
        let recorded = results.iter().find(|result| result.get("name").and_then(serde_json::Value::as_str) == Some(&name))
            .ok_or_else(|| format!("{name}: no JSON result"))?;
        let actions = case_fields.iter().find(|(key, _)| key == ":actions")
            .ok_or_else(|| format!("{name}: no :actions"))?.1.as_str();
        let mut editor = Editor::new(Buffer::new())?;
        let mut errors = Vec::new();
        for action in top_level_case_forms(actions) {
            let action_fields = fields(&action);
            let keys = parse_lisp_string(action_fields.iter().find(|(key, _)| key == ":keys")
                .ok_or_else(|| format!("{name}: action has no :keys"))?.1.trim())?;
            for notation in keys.split_whitespace() {
                if notation.chars().count() > 1 && !notation.contains('-') && notation != "RET" && notation != "DEL" && notation != "TAB" {
                    for character in notation.chars() { editor.handle_key(Key::named(omashu_emacs::keys::KeyBase::Char(character))); }
                } else {
                    editor.handle_key(Key::from_str(notation).map_err(|error| format!("{name}: invalid key {notation}: {error}"))?);
                }
                if let Some(error) = editor.last_command_error() { errors.push(error); }
            }
            if let Some((_, label)) = action_fields.iter().find(|(key, _)| key == ":snapshot") {
                let label = parse_lisp_string(label)?;
                let snapshot = recorded.get("snapshots").and_then(serde_json::Value::as_array)
                    .and_then(|snapshots| snapshots.iter().find(|snapshot| snapshot.get("label").and_then(serde_json::Value::as_str) == Some(&label)))
                    .ok_or_else(|| format!("{name}: no JSON snapshot {label}"))?;
                let expected = snapshot.get("buffer").and_then(serde_json::Value::as_str)
                    .ok_or_else(|| format!("{name}: snapshot {label} has no buffer"))?;
                compare(&mut report.mismatches, &name, &format!("snapshot {label}"), expected, &render(&editor));
            }
        }
        let expected_errors: Vec<String> = recorded.get("command_errors").and_then(serde_json::Value::as_array)
            .ok_or_else(|| format!("{name}: no command_errors"))?.iter().map(|value| value.as_str()
                .map(str::to_owned).ok_or_else(|| format!("{name}: non-string command error"))).collect::<Result<_, _>>()?;
        if errors != expected_errors { report.mismatches.push(format!("{name}: command_errors: expected {expected_errors:?}, got {errors:?}")); }
        report.replayed += 1;
    }
    Ok(report)
}

/// Replays interactive electric-pair undo cases through the same command-boundary path.
fn replay_electric_pair_undo_cases(cases_source: &str, results_source: &str) -> Result<ReplayReport, String> {
    let results: Vec<serde_json::Value> = serde_json::from_str(results_source).map_err(|error| format!("cannot parse electric-pairs-undo.json: {error}"))?;
    let mut report = ReplayReport { skipped: Vec::new(), replayed: 0, divergences: Vec::new(), mismatches: Vec::new() };
    for form in top_level_case_forms(cases_source) {
        let case_fields = fields(&form);
        let name = string_field(&case_fields, ":name")?;
        let setup = case_fields.iter().find(|(key, _)| key == ":setup").map(|(_, value)| value.as_str()).unwrap_or_default();
        let recorded = results.iter().find(|result| result.get("name").and_then(serde_json::Value::as_str) == Some(&name)).ok_or_else(|| format!("{name}: no JSON result"))?;
        let mut buffer = Buffer::new();
        if setup.contains("(insert \"word\")") { buffer.insert_str("word"); }
        else if setup.contains("(insert \"()\")") { buffer.insert_str("()"); buffer.set_point(1)?; }
        else if setup.contains("(insert \"{}\")") { buffer.insert_str("{}"); buffer.set_point(1)?; }
        if setup.contains("set-mark") { buffer.set_mark_at(0)?; buffer.set_point(buffer.size())?; }
        if setup.contains("ruby-mode") { buffer.set_mode_name("ruby-mode"); }
        if setup.contains("js-json-mode") { buffer.set_mode_name("js-json-mode"); }
        let mut editor = Editor::new(buffer)?;
        let actions = case_fields.iter().find(|(key, _)| key == ":actions").ok_or_else(|| format!("{name}: no :actions"))?.1.as_str();
        for action in top_level_case_forms(actions) {
            let action_fields = fields(&action);
            let keys = parse_lisp_string(action_fields.iter().find(|(key, _)| key == ":keys").ok_or_else(|| format!("{name}: action has no keys"))?.1.trim())?;
            for notation in keys.split_whitespace() { feed_fixture_key(&mut editor, notation, &name)?; }
            if let Some((_, label)) = action_fields.iter().find(|(key, _)| key == ":snapshot") {
                let label = parse_lisp_string(label)?;
                let expected = recorded.get("snapshots").and_then(serde_json::Value::as_array).and_then(|snapshots| snapshots.iter().find(|snapshot| snapshot.get("label").and_then(serde_json::Value::as_str) == Some(&label)))
                    .and_then(|snapshot| snapshot.get("buffer")).and_then(serde_json::Value::as_str).ok_or_else(|| format!("{name}: no snapshot {label}"))?;
                compare(&mut report.mismatches, &name, &label, expected, &render(&editor));
            }
        }
        report.replayed += 1;
    }
    Ok(report)
}

/// Replays the recorded consult-yank-pop interactions. Unlike ordinary capture
/// fixtures these cases contain action snapshots, including Vertico state.
fn replay_consult_cases(cases_source: &str, results_source: &str) -> Result<ReplayReport, String> {
    let results: Vec<serde_json::Value> = serde_json::from_str(results_source)
        .map_err(|error| format!("cannot parse consult.json: {error}"))?;
    let mut report = ReplayReport { skipped: Vec::new(), replayed: 0, divergences: Vec::new(), mismatches: Vec::new() };
    for form in top_level_case_forms(cases_source) {
        let case_fields = fields(&form);
        let name = string_field(&case_fields, ":name")?;
        let recorded = results.iter().find(|value| value.get("name").and_then(serde_json::Value::as_str) == Some(&name))
            .ok_or_else(|| format!("{name}: no JSON result"))?;
        let setup = case_fields.iter().find(|(key, _)| key == ":setup").map(|(_, value)| value.as_str()).unwrap_or("");
        // A `:diverge` case keeps every recorded check except its snapshot buffers, which the
        // spec overrides; the intended behavior is asserted by a dedicated test (navigation-m6 L9).
        let diverge = case_fields.iter().find(|(key, _)| key == ":diverge").map(|(_, value)| parse_lisp_string(value)).transpose()?;
        if let Some(reason) = &diverge { report.divergences.push(Divergence { name: name.clone(), reason: reason.clone(), after: String::new(), kill: None, error: None }); }
        let clipboard = omashu_emacs::clipboard::InMemoryClipboard::new();
        let (temporary, mut editor) = if name.contains("consult-ripgrep") {
            let (temporary, root) = consult_project_fixture()?;
            let path = if name.contains("current directory") { root.join("src/alpha.txt") } else { root.join("README.md") };
            let editor = Editor::with_clipboard(Buffer::open(path).map_err(|error| error.to_string())?, Box::new(clipboard))?;
            (Some(temporary), editor)
        } else if name.contains("project-find-file") {
            let (temporary, root) = consult_project_fixture()?;
            let editor = Editor::with_clipboard(Buffer::open(root.join("README.md")).map_err(|error| error.to_string())?, Box::new(clipboard))?;
            (Some(temporary), editor)
        } else if name.contains("consult-line") {
            let mut buffer = Buffer::new();
            buffer.insert_str("one\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nnine\nten\n");
            buffer.set_point(0)?;
            buffer.forward_line(5);
            (None, Editor::with_clipboard(buffer, Box::new(clipboard))?)
        } else {
            let mut editor = Editor::with_clipboard(Buffer::new(), Box::new(clipboard))?;
            // The recorder enters recursive-edit with the mark active at point.
            editor.handle_key(Key::from_str("C-SPC").expect("static key is valid"));
            // kill_new inserts at the front, while fixture setup lists newest first.
            for entry in consult_kill_ring_entries(setup)?.into_iter().rev() { editor.kill_ring_mut().kill_new(entry); }
            (None, editor)
        };
        let _temporary = temporary;
        if name.contains("project-find-file") { editor.handle_key(Key::from_str("H-f").expect("static key is valid")); }
        if name == "consult-ripgrep project root" { editor.handle_key(Key::from_str("H-g").expect("static key is valid")); }
        if name == "consult-ripgrep current directory" { editor.handle_key(Key::from_str("H-G").expect("static key is valid")); }
        if name.contains("consult-line") { editor.handle_key(Key::from_str("C-s").expect("static key is valid")); }
        let actions = case_fields.iter().find(|(key, _)| key == ":actions")
            .ok_or_else(|| format!("{name}: no :actions"))?.1.as_str();
        for action in top_level_case_forms(actions) {
            let action_fields = fields(&action);
            let snapshot = action_fields.iter().find(|(key, _)| key == ":snapshot").map(|(_, label)| {
                let label = parse_lisp_string(label)?;
                let snapshot = recorded.get("snapshots").and_then(serde_json::Value::as_array)
                    .and_then(|snapshots| snapshots.iter().find(|value| value.get("label").and_then(serde_json::Value::as_str) == Some(&label)))
                    .ok_or_else(|| format!("{name}: no JSON snapshot {label}"))?;
                Ok::<_, String>((label, snapshot))
            }).transpose()?;
            if let Some((_, keys)) = action_fields.iter().find(|(key, _)| key == ":keys") {
                let keys = parse_lisp_string(keys)?;
                if name.contains("consult-ripgrep") && keys == "C-n" {
                    let snapshot = snapshot.as_ref().ok_or_else(|| format!("{name}: ripgrep selection has no snapshot"))?.1;
                    select_recorded_ripgrep_candidate(&mut editor, snapshot, &name)?;
                } else {
                    for notation in keys.split_whitespace() { feed_fixture_key(&mut editor, notation, &name)?; }
                }
            }
            if action_fields.iter().any(|(key, _)| key == ":wait") { wait_for_ripgrep(&mut editor, &name)?; }
            if let Some((label, snapshot)) = snapshot {
                compare_consult_snapshot(&mut report.mismatches, &name, &label, snapshot, &editor, diverge.is_none())?;
                if name.contains("consult-ripgrep") && snapshot.get("vertico_index").and_then(serde_json::Value::as_i64).is_some_and(|index| index >= 0) {
                    select_recorded_ripgrep_candidate(&mut editor, snapshot, &name)?;
                }
            }
        }
        let expected = recorded.get("final_buffer").and_then(serde_json::Value::as_str)
            .ok_or_else(|| format!("{name}: no final_buffer"))?;
        compare(&mut report.mismatches, &name, "final_buffer", expected, &render(&editor));
        report.replayed += 1;
    }
    Ok(report)
}

fn wait_for_ripgrep(editor: &mut Editor, name: &str) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        editor.poll_processes();
        if editor.process_live_count() == 0 && editor.minibuffer().is_some_and(|view| !view.candidates.is_empty()) { return Ok(()); }
        std::thread::sleep(Duration::from_millis(5));
    }
    Err(format!("{name}: ripgrep did not complete before timeout"))
}

fn consult_project_fixture() -> Result<(tempfile::TempDir, PathBuf), String> {
    let temporary = tempfile::tempdir().map_err(|error| format!("cannot make project fixture: {error}"))?;
    let root = temporary.path().join("consult-project");
    fs::create_dir_all(root.join("src")).map_err(|error| error.to_string())?;
    fs::create_dir_all(root.join("nested/deep")).map_err(|error| error.to_string())?;
    for (path, contents) in [
        (".gitignore", "ignored.txt\n"), ("README.md", "project readme\n"),
        ("nested/deep/gamma.txt", "gamma needle\n"), ("src/alpha.txt", "alpha needle\n"),
        ("src/beta.txt", "beta needle\n"), ("untracked.txt", "untracked extra\n"),
        ("ignored.txt", "ignored needle\n"),
    ] { fs::write(root.join(path), contents).map_err(|error| error.to_string())?; }
    for args in [["init", "-q"].as_slice(), ["add", ".gitignore", "README.md", "src", "nested"].as_slice()] {
        if !Command::new("git").args(args).current_dir(&root).status().map_err(|error| error.to_string())?.success() {
            return Err(format!("git {args:?} failed"));
        }
    }
    Ok((temporary, root))
}

fn consult_kill_ring_entries(setup: &str) -> Result<Vec<String>, String> {
    let tail = setup.split("setq kill-ring '").nth(1).ok_or_else(|| "consult setup has no kill-ring".to_owned())?;
    let list = tail.split("kill-ring-yank-pointer").next().unwrap_or(tail);
    let mut entries = Vec::new();
    let mut rest = list;
    while let Some(index) = rest.find('"') {
        let value = parse_lisp_string(&rest[index..])?;
        let consumed = rest[index + 1..].find('"').ok_or_else(|| "unterminated consult kill".to_owned())? + 2;
        entries.push(value);
        rest = &rest[index + consumed..];
    }
    Ok(entries)
}

fn select_recorded_ripgrep_candidate(editor: &mut Editor, snapshot: &serde_json::Value, case: &str) -> Result<(), String> {
    let expected = string_array(snapshot, "candidates")?.get(snapshot.get("vertico_index").and_then(serde_json::Value::as_u64).ok_or_else(|| format!("{case}: ripgrep snapshot has no selection"))? as usize)
        .ok_or_else(|| format!("{case}: ripgrep selection is outside candidates"))?.to_owned();
    let candidates = editor.minibuffer().map(|view| view.candidates.len()).ok_or_else(|| format!("{case}: ripgrep minibuffer is inactive"))?;
    for key in ["C-n", "C-p"] {
        for _ in 0..candidates {
            if editor.minibuffer().and_then(|view| view.candidates.into_iter().find(|candidate| candidate.selected).map(|candidate| candidate.text)) == Some(expected.clone()) { return Ok(()); }
            editor.handle_key(Key::from_str(key).expect("static key is valid"));
        }
    }
    Err(format!("{case}: recorded ripgrep candidate {expected:?} was not selectable"))
}

fn compare_consult_snapshot(mismatches: &mut Vec<String>, case: &str, label: &str, snapshot: &serde_json::Value, editor: &Editor, compare_buffer: bool) -> Result<(), String> {
    if compare_buffer && let Some(recorded_buffer) = snapshot.get("buffer").and_then(serde_json::Value::as_str) {
        compare(mismatches, case, &format!("snapshot {label} buffer"), recorded_buffer, &render(editor));
    }
    let expected_prompt = snapshot.get("prompt").and_then(serde_json::Value::as_str);
    match (expected_prompt, editor.minibuffer()) {
        (None, None) => {}
        (Some(prompt), Some(view)) => {
            // The ivy counter prefixes the prompt. The recorder's run directory is
            // dynamic, so normalize only that prefix and compare all remaining bytes.
            let contents = snapshot.get("contents").and_then(serde_json::Value::as_str)
                .ok_or_else(|| format!("{case}: {label}: no contents"))?;
            let expected_prompt = normalize_consult_run_directory(prompt);
            let actual_suffix = if prompt.starts_with("Find file in ") {
                view.display_prompt.find("Find file in ").map(|index| &view.display_prompt[index..])
            } else {
                view.display_prompt.find(prompt).map(|index| &view.display_prompt[index..])
            }.unwrap_or(&view.display_prompt);
            let actual_prompt = normalize_consult_run_directory(actual_suffix);
            let expected_display = format!("{expected_prompt}{contents}");
            if actual_prompt != expected_display { mismatches.push(format!("{case}: snapshot {label} prompt/contents: expected {expected_display:?}, got {actual_prompt:?}")); }
            let expected_candidates = string_array(snapshot, "candidates")?;
            let actual_candidates = view.candidates.iter().map(|line| line.text.clone()).collect::<Vec<_>>();
            let expected_index = snapshot.get("vertico_index").and_then(serde_json::Value::as_i64).ok_or_else(|| format!("{case}: {label}: no vertico_index"))?;
            if case.contains("consult-ripgrep") {
                let mut expected = expected_candidates.clone();
                let mut actual = actual_candidates.clone();
                expected.sort();
                actual.sort();
                if expected != actual { mismatches.push(format!("{case}: snapshot {label} candidates: expected set {expected:?}, got {actual:?}")); }
                // Async output order is deliberately not an oracle; actions that
                // preview or accept a result select its recorded candidate by text.
            } else {
                if expected_candidates != actual_candidates { mismatches.push(format!("{case}: snapshot {label} candidates: expected {expected_candidates:?}, got {actual_candidates:?}")); }
                let actual_index = view.candidates.iter().position(|line| line.selected).map(|index| index as i64).unwrap_or(-1);
                if expected_index != actual_index { mismatches.push(format!("{case}: snapshot {label} index: expected {expected_index}, got {actual_index}")); }
            }
        }
        (expected, actual) => mismatches.push(format!("{case}: snapshot {label} minibuffer: expected prompt {expected:?}, got {actual:?}")),
    }
    Ok(())
}

fn normalize_consult_run_directory(prompt: &str) -> String {
    let Some(start) = prompt.find("Find file in ") else { return prompt.to_owned(); };
    let prefix_end = start + "Find file in ".len();
    let Some(project) = prompt[prefix_end..].find("consult-project") else { return prompt.to_owned(); };
    format!("{}<RUN>/{}", &prompt[..prefix_end], &prompt[prefix_end + project..])
}

struct RecordedResult {
    name: String,
    after: String,
    kill: Option<String>,
    error: Option<String>,
}

fn parse_results(source: &str, group: &str) -> Result<Vec<RecordedResult>, String> {
    let values = serde_json::from_str::<Vec<serde_json::Value>>(source)
        .map_err(|error| format!("cannot parse {group}.json: {error}"))?;
    values.into_iter().map(|value| {
        let object = value.as_object().ok_or_else(|| format!("{group}.json: result is not an object"))?;
        let string = |field: &str| object.get(field).and_then(serde_json::Value::as_str)
            .map(str::to_owned).ok_or_else(|| format!("{group}.json: missing string {field}"));
        let optional_string = |field: &str| match object.get(field) {
            Some(serde_json::Value::Null) | None => Ok(None),
            Some(value) => value.as_str().map(|value| Some(value.to_owned()))
                .ok_or_else(|| format!("{group}.json: {field} is not string or null")),
        };
        Ok(RecordedResult { name: string("name")?, after: string("after")?, kill: optional_string("kill")?, error: optional_string("error")? })
    }).collect()
}

struct Definition {
    name: String,
    before: String,
    mode: Option<String>,
    setup: Option<String>,
    diverge: Option<String>,
    action: Action,
}

enum Action {
    Keys(String),
    Command(String),
    SelfInsert(char),
}

fn parse_cases(source: &str) -> Result<Vec<Definition>, String> {
    top_level_case_forms(source).into_iter().map(|form| {
        let fields = fields(&form);
        let name = string_field(&fields, ":name")?;
        let before = string_field(&fields, ":before")?;
        let mode = fields.iter().find(|(key, _)| key == ":mode")
            .map(|(_, value)| value.split_whitespace().next().unwrap_or_default().to_owned());
        let setup = fields.iter().find(|(key, _)| key == ":setup").map(|(_, value)| value.trim().to_owned());
        let diverge = fields.iter().find(|(key, _)| key == ":diverge")
            .map(|(_, value)| parse_lisp_string(value)).transpose()?;
        let action = if let Some(keys) = fields.iter().find(|(key, _)| key == ":keys") {
            Action::Keys(parse_lisp_string(keys.1.trim())?)
        } else {
            let command = fields.iter().find(|(key, _)| key == ":command")
                .ok_or_else(|| format!("{name}: no :command or :keys"))?.1.trim();
            if command.starts_with("(lambda") {
                if command.contains("join-line -1") {
                    Action::Command("fiachetti/join-next-line".to_owned())
                } else {
                    let event = command.split("last-command-event ?").nth(1)
                        .and_then(|tail| tail.chars().next())
                        .ok_or_else(|| format!("{name}: unsupported command lambda"))?;
                    Action::SelfInsert(event)
                }
            } else {
                Action::Command(command.split_whitespace().next().unwrap_or_default().to_owned())
            }
        };
        Ok(Definition { name, before, mode, setup, diverge, action })
    }).collect()
}

fn top_level_case_forms(source: &str) -> Vec<String> {
    let mut forms = Vec::new();
    let mut depth = 0usize;
    let mut start = None;
    let mut quoted = false;
    let mut escaped = false;
    for (index, character) in source.char_indices() {
        if quoted {
            if escaped { escaped = false; } else if character == '\\' { escaped = true; } else if character == '"' { quoted = false; }
            continue;
        }
        if character == '"' { quoted = true; continue; }
        match character {
            '(' => {
                depth += 1;
                if depth == 2 { start = Some(index); }
            }
            ')' => {
                if depth == 2 { forms.push(source[start.take().expect("case start")..=index].to_owned()); }
                depth = depth.saturating_sub(1);
            }
            _ => {}
        }
    }
    forms
}

fn fields(form: &str) -> Vec<(String, String)> {
    let inner = &form[1..form.len() - 1];
    let mut keys = Vec::new();
    let mut depth = 0usize;
    let mut quoted = false;
    let mut escaped = false;
    for (index, character) in inner.char_indices() {
        if quoted {
            if escaped { escaped = false; } else if character == '\\' { escaped = true; } else if character == '"' { quoted = false; }
            continue;
        }
        if character == '"' { quoted = true; continue; }
        match character {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ':' if depth == 0 => {
                let end = inner[index + 1..].find(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
                    .map(|offset| index + 1 + offset).unwrap_or(inner.len());
                keys.push((inner[index..end].to_owned(), index, end));
            }
            _ => {}
        }
    }
    keys.iter().enumerate().map(|(position, (key, _, end))| {
        let value_end = keys.get(position + 1).map(|(_, start, _)| *start).unwrap_or(inner.len());
        (key.clone(), inner[*end..value_end].trim().to_owned())
    }).collect()
}

fn string_field(fields: &[(String, String)], name: &str) -> Result<String, String> {
    fields.iter().find(|(key, _)| key == name)
        .ok_or_else(|| format!("missing {name}"))
        .and_then(|(_, value)| parse_lisp_string(value))
}

fn parse_lisp_string(value: &str) -> Result<String, String> {
    let Some(rest) = value.strip_prefix('"') else { return Err(format!("expected Lisp string: {value}")); };
    let mut output = String::new();
    let mut escaped = false;
    for character in rest.chars() {
        if escaped {
            output.push(match character { 'n' => '\n', 'r' => '\r', 't' => '\t', other => other });
            escaped = false;
        } else if character == '\\' { escaped = true; }
        else if character == '"' { return Ok(output); }
        else { output.push(character); }
    }
    Err(format!("unterminated Lisp string: {value}"))
}

fn setup_is_supported(setup: Option<&str>) -> bool {
    setup.is_none_or(|setup| {
        setup.contains("delete-selection-mode")
            || setup.contains("electric-pair-mode")
            || setup.contains("kill-new")
            || (setup.contains("kill-line 1") && setup.contains("last-command 'kill-region"))
    })
}

fn apply_setup(editor: &mut Editor, setup: Option<&str>) -> Result<(), String> {
    let Some(setup) = setup else { return Ok(()); };
    if let Some(index) = setup.find("kill-new") {
        let value = parse_lisp_string(setup[index + "kill-new".len()..].trim_start_matches([')', ' ']))?;
        editor.kill_ring_mut().kill_new(&value);
    }
    if setup.contains("kill-line 1") {
        editor.run_command_by_name("kill-line")?;
    }
    Ok(())
}

fn editor_from_markers(before: &str) -> Result<Editor, String> {
    let mut text = String::new();
    let mut point = None;
    let mut mark = None;
    for character in before.chars() {
        match character {
            '▮' => point = Some(text.chars().count()),
            '◆' => mark = Some(text.chars().count()),
            character => text.push(character),
        }
    }
    let mut buffer = Buffer::new();
    buffer.insert_str(&text);
    buffer.set_point(point.unwrap_or(0))?;
    if let Some(mark) = mark { buffer.set_mark_at(mark)?; }
    Editor::new(buffer)
}

fn run_action(editor: &mut Editor, action: &Action) -> Result<(), String> {
    match action {
        Action::Keys(keys) => {
            for notation in keys.split_whitespace() {
                editor.handle_key(Key::from_str(notation).map_err(|error| format!("invalid fixture key {notation}: {error}"))?);
            }
            Ok(())
        }
        Action::Command(name) => {
            let _ = editor.run_command_by_name(name);
            Ok(())
        }
        Action::SelfInsert(character) => {
            editor.handle_key(Key::named(omashu_emacs::keys::KeyBase::Char(*character)));
            Ok(())
        }
    }
}

fn render(editor: &Editor) -> String {
    let buffer = editor.buffer();
    let point = buffer.point_char_index();
    let mark = buffer.active_mark_char_index();
    let mut rendered = String::new();
    for (index, character) in buffer.contents().chars().enumerate() {
        if index == point { rendered.push('▮'); }
        if mark == Some(index) { rendered.push('◆'); }
        rendered.push(character);
    }
    if point == buffer.contents().chars().count() { rendered.push('▮'); }
    if mark == Some(buffer.contents().chars().count()) { rendered.push('◆'); }
    rendered
}

fn compare(mismatches: &mut Vec<String>, case: &str, field: &str, expected: &str, actual: &str) {
    if expected != actual { mismatches.push(format!("{case}: {field}: expected {expected:?}, got {actual:?}")); }
}

fn compare_option(mismatches: &mut Vec<String>, case: &str, field: &str, expected: &Option<String>, actual: &Option<String>) {
    if expected != actual { mismatches.push(format!("{case}: {field}: expected {expected:?}, got {actual:?}")); }
}

/// Puts point at the start of the dired entry named `name` (as `dired-goto-file` does), by searching
/// the listing the editor actually renders rather than assuming its line layout.
fn dired_goto_name(editor: &mut omashu_emacs::editor::Editor, name: &str) -> Result<(), String> {
    let contents = editor.buffer().contents();
    let mut line_start = 0;
    for line in contents.split_inclusive('\n') {
        let text = line.trim_end_matches('\n');
        if text.ends_with(&format!(" {name}")) || text.ends_with(&format!(" {name}/")) {
            let byte = text.rfind(name).expect("name found");
            let column = text[..byte].chars().count();
            return editor.goto_char(line_start + column);
        }
        line_start += line.chars().count();
    }
    Err(format!("dired entry {name} not found in the listing"))
}
