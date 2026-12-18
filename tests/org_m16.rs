use my_emacs::{buffer::Buffer, theme::Theme};
use tempfile::tempdir;

fn org(source: &str) -> Buffer {
    let directory = tempdir().unwrap();
    let path = directory.path().join("recorded.org");
    std::fs::write(&path, source).unwrap();
    Buffer::open(path).unwrap()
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
    let buffer = org(corpus);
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
