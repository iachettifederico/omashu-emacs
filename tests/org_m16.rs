use my_emacs::{buffer::Buffer, editor::Editor, keys::Key, render::{bottom_area_layout, layout_frame_windows}, theme::Theme};
use tempfile::tempdir;

fn org(source: &str) -> Buffer {
    let directory = tempdir().unwrap();
    let path = directory.path().join("recorded.org");
    std::fs::write(&path, source).unwrap();
    Buffer::open(path).unwrap()
}

fn folding_source() -> &'static str { "* One\n** Two\n*** Three\nbody\n** Four\nbody four\n* Five\nbody five\n\n- item\n| x | y |\n|---+---|\n| 1 | 2 |\nplain\n" }
fn press(editor: &mut Editor, key: &str) { editor.handle_key(key.parse::<Key>().unwrap()); }
// S1 recordings were captured without org-modern, so their replay buffers disable the S3 hook.
fn disable_org_modern(editor: &mut Editor) { if editor.buffer().org_modern() { editor.run_command_by_name("org-modern-mode").unwrap(); } }
fn visible(buffer: &Buffer) -> String {
    (0..buffer.line_count()).filter_map(|line| {
        let text = buffer.visible_line_text(line)?;
        let start = buffer.line_start(line).unwrap_or(0);
        if text.is_empty() && (buffer.line_char_len(line).unwrap_or(0) > 0 || buffer.invisible_ranges().iter().any(|range| range.start <= start && start < range.end)) { None } else { Some(text) }
    }).collect::<Vec<_>>().join("\n")
}

#[test]
fn org_recorded_folding_cycles_and_startup_replay() {
    let mut editor = Editor::new(org(folding_source())).unwrap();
    disable_org_modern(&mut editor);
    assert_eq!(visible(&editor.buffer()), folding_source());
    let recording = recorded();
    editor.goto_char(0).unwrap();
    for step in recording["folding"]["tab"].as_array().unwrap() {
        press(&mut editor, "TAB");
        assert_eq!(visible(&editor.buffer()), step["visible"].as_str().unwrap());
        assert_eq!(editor.echo_message(), step["messages"][0].as_str().unwrap());
    }
    for step in recording["folding"]["shift_tab"].as_array().unwrap() {
        press(&mut editor, "S-<tab>");
        assert_eq!(visible(&editor.buffer()), step["visible"].as_str().unwrap());
        assert_eq!(editor.echo_message(), step["messages"].as_array().unwrap().last().unwrap().as_str().unwrap());
    }
}

#[test]
fn folded_org_subtree_projects_ellipsis_and_preserves_link_ranges() {
    let mut editor = Editor::new(org("* One\n[[target][shown]]\n* Two\n")).unwrap();
    disable_org_modern(&mut editor);
    editor.goto_char(0).unwrap();
    press(&mut editor, "TAB");
    let bottom = bottom_area_layout(8, "", None);
    let frame = layout_frame_windows(30, 8, &bottom, editor.render_window_inputs(30, bottom.buffer_rows));
    assert_eq!(&frame.windows[0].rows[..2], ["* One...", "* Two"]);
    editor.goto_char(7).unwrap();
    press(&mut editor, "S-<tab>");
    assert_eq!(editor.buffer().point_char_index(), 0, "global folding normalizes point to its heading");
    press(&mut editor, "S-<tab>");
    press(&mut editor, "S-<tab>");
    assert_eq!(editor.buffer().visible_line_text(1), Some("shown".into()));
    editor.goto_char(5).unwrap();
    press(&mut editor, "TAB");
    press(&mut editor, "x");
    press(&mut editor, "C-/");
    press(&mut editor, "TAB");
    assert_eq!(editor.buffer().visible_line_text(1), Some("shown".into()));
}

#[test]
fn newline_at_a_folded_heading_stays_after_its_hidden_body() {
    let mut editor = Editor::new(org("* One\nbody\n* Two\n")).unwrap();
    disable_org_modern(&mut editor);
    editor.goto_char(0).unwrap();
    press(&mut editor, "TAB");
    editor.goto_char(5).unwrap();
    press(&mut editor, "RET");
    let bottom = bottom_area_layout(8, "", None);
    let frame = layout_frame_windows(30, 8, &bottom, editor.render_window_inputs(30, bottom.buffer_rows));
    assert_eq!(&frame.windows[0].rows[..3], ["* One...", "", "* Two"]);
}

#[test]
fn org_tab_falls_through_and_plain_buffers_do_not_fold() {
    let mut list = Editor::new(org(folding_source())).unwrap();
    list.goto_char(folding_source().find("- item").unwrap()).unwrap();
    press(&mut list, "TAB");
    assert_eq!(list.echo_message(), "");
    let mut table = Editor::new(org(folding_source())).unwrap();
    table.goto_char(folding_source().find("| x").unwrap()).unwrap();
    press(&mut table, "TAB");
    assert_eq!(table.echo_message(), "EMPTY ENTRY");
    let mut plain_buffer = Buffer::new();
    plain_buffer.insert_str("* Heading\nbody\n");
    let mut plain = Editor::new(plain_buffer).unwrap();
    press(&mut plain, "TAB");
    assert!(plain.buffer().invisible_ranges().is_empty());
}

#[test]
fn org_extension_selects_mode_and_scans_recorded_base_constructs() {
    let buffer = org("#+TITLE: Title\n* TODO [#A] Top :tag:\n** DONE Closed\n*bold* /italic/ _underline_ =verbatim= ~code~ +strike+\n[[https://example.test/path][description]] https://example.test/bare\n- [ ] item\n#+begin_src ruby\nputs :ruby\n#+end_src\n| x | y |\n");
    assert_eq!(buffer.mode_name(), "org-mode");
    let spans = buffer.highlights(0, usize::MAX);
    for expected in [
        (0, 0, 8, "org-document-info-keyword"), (0, 9, 14, "org-document-title"),
        (1, 0, 2, "org-level-1"), (1, 2, 6, "(org-todo org-todo org-level-1)"),
        (2, 3, 7, "(org-done org-done org-level-2)"), (3, 0, 6, "(bold)"),
        (3, 7, 15, "(italic)"), (3, 16, 27, "(underline)"), (3, 28, 38, "(org-verbatim)"),
        (3, 39, 45, "(org-code)"), (3, 46, 54, "((:strike-through t))"),
        (4, 0, 28, "org-link"), (4, 43, 67, "org-link"), (5, 0, 1, "(org-list-dt)"),
        (5, 2, 5, "(org-checkbox)"), (6, 0, 16, "org-block-begin-line"),
        (7, 0, 4, "(font-lock-builtin-face org-block)"), (8, 0, 9, "org-block-end-line"), (9, 0, 9, "org-table"),
    ] { assert!(spans.iter().any(|span| span == &(expected.0, expected.1, expected.2, expected.3.into())), "missing {expected:?} in {spans:?}"); }
}

#[test]
fn doom_one_has_the_recorded_org_faces() {
    let theme = Theme::load();
    assert_eq!(theme.face("org-level-1").foreground.hex(), "#a9a1e1");
    assert_eq!(theme.face("org-todo").foreground.hex(), "#ff6c6b");
    assert!(theme.face("org-link").underline);
}

#[test]
fn org_recorded_templates_and_shot_commands_replay() {
    let recording = recorded();
    for cases in ["empty", "wrapping"] {
        for case in recording["templates"][cases].as_array().unwrap() {
            let source = if cases == "empty" { "" } else { "before\nselected\nafter\n" };
            let mut editor = Editor::new(org(source)).unwrap();
            if cases == "wrapping" {
                editor.goto_char(7).unwrap();
                editor.eval_result("Editor::Buffer.set_mark(15)", "template-region").unwrap();
            }
            press(&mut editor, "C-c");
            press(&mut editor, "C-,");
            let prompt = editor.minibuffer().unwrap();
            assert!(prompt.display_prompt.ends_with(recording["templates"]["prompt"].as_str().unwrap()));
            let expected = recording["templates"]["candidates"].as_array().unwrap().iter().map(|key| key.as_str().unwrap().to_owned()).collect::<Vec<_>>();
            assert_eq!(prompt.candidates.into_iter().map(|candidate| candidate.text).collect::<Vec<_>>(), expected[..10]);
            press(&mut editor, case["key"].as_str().unwrap());
            press(&mut editor, "RET");
            assert_eq!(editor.buffer().contents(), case["text"].as_str().unwrap());
            assert_eq!(editor.buffer().point_char_index(), case["point"].as_u64().unwrap() as usize - 1);
            assert_eq!(editor.buffer().region_active(), case["region_active"].as_bool().unwrap_or(false));
        }
    }
    let mut tempo = Editor::new(org("<s")).unwrap();
    tempo.goto_char(2).unwrap();
    press(&mut tempo, "TAB");
    assert_eq!(tempo.buffer().contents(), recording["templates"]["s_tab_text"].as_str().unwrap());
    assert_eq!(tempo.buffer().point_char_index(), recording["templates"]["s_tab_point"].as_u64().unwrap() as usize - 1);

    for name in ["out_of_order", "insert_and_populate", "numeric_prefix"] {
        let case = &recording["shots"][name];
        let mut editor = Editor::new(org(case["before"].as_str().unwrap())).unwrap();
        editor.goto_char(case["before_point"].as_u64().unwrap() as usize - 1).unwrap();
        if name == "insert_and_populate" { editor.goto_char(14).unwrap(); }
        if name == "numeric_prefix" { press(&mut editor, "C-u"); press(&mut editor, "5"); }
        editor.run_command_by_name(if name == "insert_and_populate" { "fiachetti/insert-and-populate-org-shots" } else { "fiachetti/populate-org-shots" }).unwrap();
        assert_eq!(editor.buffer().contents(), case["after"].as_str().unwrap());
        assert_eq!(editor.buffer().point_char_index(), case["after_point"].as_u64().unwrap() as usize - 1);
        assert_eq!(editor.echo_message(), "");
    }
}

fn recorded() -> serde_json::Value {
    serde_json::from_str(include_str!("../fixtures/org-m16-core.json")).unwrap()
}

fn merged_face(run: &serde_json::Value) -> Option<String> {
    let face = run["face"].as_str();
    let font_lock_face = run["font_lock_face"].as_str();
    match (face, font_lock_face) {
        (Some(face), Some(font_lock_face)) => Some(format!("({face} {font_lock_face})")),
        (Some(face), None) | (None, Some(face)) => Some(face.to_owned()),
        (None, None) => None,
    }
}

fn excluded_native_src_face(face: &str) -> bool {
    // S1 supplies Org's outer block face. Native src-body fontification belongs
    // to S4, where the language injection owns these inner face combinations.
    matches!(face, "(font-lock-builtin-face org-block)" | "(font-lock-constant-face org-block)" | "(font-lock-string-face org-block)")
}

#[test]
fn org_recorded_face_runs_replay_exactly() {
    let recording = recorded();
    let corpus = recording["faces"]["corpus"].as_str().unwrap();
    let mut buffer = org(corpus);
    buffer.set_org_modern(false);
    let mut expected = Vec::new();
    for run in recording["faces"]["font-lock"]["runs"].as_array().unwrap() {
        let Some(face) = merged_face(run) else { continue; };
        if excluded_native_src_face(&face) { continue; }
        let start = run["start"].as_u64().unwrap() as usize - 1;
        let mut end = run["end"].as_u64().unwrap() as usize - 1;
        while end > start && corpus.as_bytes()[end - 1] == b'\n' { end -= 1; }
        if start < end { expected.push((start, end, face)); }
    }
    let actual = buffer.highlights(0, usize::MAX).into_iter().map(|(line, start, end, face)| {
        (buffer.line_start(line).unwrap() + start, buffer.line_start(line).unwrap() + end, face)
    }).filter(|(_, _, face)| !excluded_native_src_face(face)).collect::<Vec<_>>();
    let mismatches = expected.iter().filter(|run| !actual.contains(run)).count()
        + actual.iter().filter(|run| !expected.contains(run)).count();
    assert_eq!(mismatches, 0, "recorded face replay mismatches: {mismatches}\nexpected: {expected:?}\nactual: {actual:?}");
}

#[test]
fn doom_one_resolves_every_recorded_face_to_its_palette_color() {
    let theme = Theme::load();
    let expected = [
        ("org-document-info-keyword", "#5b6268"), ("org-document-title", "#a9a1e1"),
        ("org-document-info", "#5b6268"), ("font-lock-comment-face", "#5b6268"),
        ("org-level-1", "#a9a1e1"), ("org-level-2", "#51afef"), ("org-level-3", "#98be65"),
        ("org-level-4", "#ecbe7b"), ("org-todo", "#ff6c6b"), ("org-done", "#98be65"),
        ("org-priority", "#ff6c6b"), ("org-headline-done", "#98be65"), ("org-tag", "#5b6268"),
        ("bold", "#bbc2cf"), ("italic", "#bbc2cf"), ("underline", "#bbc2cf"),
        ("org-verbatim", "#98be65"), ("org-code", "#98be65"), ("org-link", "#51afef"),
        ("org-list-dt", "#c678dd"), ("org-checkbox", "#5b6268"), ("org-block-begin-line", "#5b6268"),
        ("org-block", "#bbc2cf"), ("org-block-end-line", "#5b6268"), ("org-quote", "#bbc2cf"),
        ("org-table", "#98be65"), ("org-table-row", "#98be65"), ("font-lock-builtin-face", "#c678dd"),
        ("font-lock-constant-face", "#a9a1e1"), ("font-lock-string-face", "#98be65"),
    ];
    for (face, color) in expected { assert_eq!(theme.face(face).foreground.hex(), color, "{face}"); }
}

/// TAB in org-mode keeps yasnippet's field navigation: an active snippet field wins over org-cycle, exactly as
/// yas-keymap shadows org-mode-map in Emacs.
#[test]
fn org_tab_moves_between_snippet_fields_before_cycling() {
    let temp = tempdir().unwrap();
    let snippets = temp.path().join("snippets/org-mode");
    std::fs::create_dir_all(&snippets).unwrap();
    std::fs::write(snippets.join("blk.yasnippet"), "# key: blk\n# name: block\n# --\n#+begin_${1:src} ${2:lang}\n$0\n#+end_$1").unwrap();
    let mut editor = Editor::new(org("* Heading\n")).unwrap();
    editor.eval_result(&format!("Editor.set_default(:snippets_config_dir, {:?}); Editor.set_default(:snippets_fallback_dir, {:?})", temp.path().join("snippets").display().to_string(), temp.path().join("none").display().to_string()), "org-snippets").unwrap();
    let end = editor.buffer().size();
    editor.goto_char(end).unwrap();
    editor.insert_current_text("blk");
    // org-mode-map binds <backtab> to org-shifttab, shadowing the global yas binding (as in Emacs), so expand by name.
    editor.run_command_by_name("yas-expand").unwrap();
    assert_eq!(editor.snippet_active_field(), Some(1));
    press(&mut editor, "TAB");
    assert_eq!(editor.snippet_active_field(), Some(2), "TAB must advance the active snippet field, not run org-cycle");
    assert!(editor.buffer().contents().starts_with("* Heading\n#+begin_src lang"));
}
