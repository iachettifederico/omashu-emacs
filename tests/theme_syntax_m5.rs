use omashu_emacs::{
    render::{build_line_spans, StyledRun},
    theme::{capture_face, capture_face_for_language, Theme},
};

#[test]
fn capture_names_map_to_documented_emacs_faces_and_fall_back_by_prefix() {
    let cases = [
        ("keyword", "font-lock-keyword-face"),
        ("keyword.directive", "font-lock-keyword-face"),
        ("string.special", "font-lock-string-face"),
        ("comment.documentation", "font-lock-doc-face"),
        ("comment.line", "font-lock-comment-face"),
        ("function", "font-lock-function-name-face"),
        ("function.method", "font-lock-function-name-face"),
        ("function.call", "font-lock-function-call-face"),
        ("function.method.call", "font-lock-function-call-face"),
        ("type.builtin", "font-lock-type-face"),
        ("constant.builtin", "font-lock-constant-face"),
        ("boolean", "font-lock-constant-face"),
        ("number", "font-lock-number-face"),
        ("variable.builtin", "font-lock-builtin-face"),
        ("variable", "font-lock-variable-use-face"),
        ("variable.parameter", "font-lock-variable-name-face"),
        ("property", "font-lock-property-use-face"),
        ("operator", "font-lock-operator-face"),
        ("punctuation.bracket", "font-lock-bracket-face"),
        ("punctuation.delimiter", "font-lock-delimiter-face"),
        ("punctuation.special", "font-lock-punctuation-face"),
        ("escape", "font-lock-escape-face"),
        ("tag", "font-lock-function-name-face"),
        ("attribute", "font-lock-property-name-face"),
    ];
    for (capture, face) in cases {
        assert_eq!(capture_face(capture), face, "{capture}");
    }
    assert_eq!(capture_face("type.unknown"), "font-lock-type-face");
    assert_eq!(capture_face("unknown.capture"), "default");
}

#[test]
fn markdown_and_erb_captures_use_their_recorded_mode_faces() {
    let theme = Theme::load();
    for (capture, face) in [
        ("markdown:text.title.1", "markdown-header-face-1"),
        ("markdown:text.title.2", "markdown-header-face-2"),
        ("markdown:heading.marker.1", "markdown-header-delimiter-face"),
        ("markdown:list.marker", "markdown-list-face"),
        ("markdown:text.strong", "markdown-bold-face"),
        ("markdown:text.emphasis", "markdown-italic-face"),
        ("markdown:text.literal.inline", "markdown-inline-code-face"),
        ("markdown:text.literal.block", "markdown-pre-face"),
        ("markdown:text.uri", "markdown-url-face"),
        ("erb:keyword", "web-mode-block-delimiter-face"),
    ] {
        assert_eq!(capture_face(capture), face, "{capture}");
        assert_eq!(theme.face(capture_face(capture)).foreground, theme.face(face).foreground);
    }
    assert_eq!(capture_face_for_language("html", "tag"), capture_face("tag"));
    assert_eq!(capture_face_for_language("ruby", "keyword"), capture_face("keyword"));
}

#[test]
fn bundled_theme_uses_recorded_default_colors_and_default_foreground_fallback() {
    let theme = Theme::load();
    assert_eq!(theme.face("default").foreground.hex(), "#f6f3e8");
    assert_eq!(theme.face("default").background.unwrap().hex(), "#000000");
    assert_eq!(theme.face("font-lock-keyword-face").foreground.hex(), "#96cbfe");
    assert_eq!(theme.face("cursor").foreground, theme.face("default").foreground);
    assert_eq!(theme.face("minibuffer-prompt").foreground.hex(), "#96cbfe");
}

#[test]
fn theme_loads_the_recorded_hl_line_face_without_changing_existing_face_colors() {
    let theme = Theme::load();
    // Recorded from doom-ir-black with hl-line loaded (dired-m7 L17); an earlier hand-written #1c1f24 was wrong.
    assert_eq!(theme.face("hl-line").background.unwrap().hex(), "#121212");
    assert_eq!(theme.face("default").background.unwrap().hex(), "#000000");
    assert_eq!(theme.face("region").background.unwrap().hex(), "#353535");
    assert_eq!(theme.face("mode-line").background.unwrap().hex(), "#3f444a");
}

#[test]
fn span_builder_clips_highlights_and_resolves_overlap_without_splitting_multibyte_text() {
    let spans = build_line_spans(
        "aébcdef",
        &[(0, 5, "keyword".into()), (1, 3, "string".into())],
        1..6,
    );
    assert_eq!(spans, vec![
        StyledRun { text: "éb".into(), face: "font-lock-string-face".into() },
        StyledRun { text: "cd".into(), face: "font-lock-keyword-face".into() },
        StyledRun { text: "e".into(), face: "default".into() },
    ]);
}

#[test]
fn span_builder_joins_adjacent_faces_and_leaves_unhighlighted_lines_default() {
    assert_eq!(
        build_line_spans("abcdef", &[(1, 3, "number".into()), (3, 5, "number".into())], 0..6),
        vec![
            StyledRun { text: "a".into(), face: "default".into() },
            StyledRun { text: "bcde".into(), face: "font-lock-number-face".into() },
            StyledRun { text: "f".into(), face: "default".into() },
        ],
    );
    assert_eq!(
        build_line_spans("éx", &[], 0..2),
        vec![StyledRun { text: "éx".into(), face: "default".into() }],
    );
}

// syntax-m5 L6 (user screenshot): "the selected file has no contrast" (near-white text on #96CBFE).
// The selected candidate uses the theme's own ivy-current-match face, and must stay readable.
#[test]
fn selected_candidate_uses_ivy_current_match_with_readable_contrast() {
    use omashu_emacs::theme::Theme;
    let theme = Theme::load();
    let (background, foreground) = theme.candidate_selection();
    assert_eq!(background.hex(), "#2257a0", "ivy-current-match background from fixtures/theme.json");
    assert_eq!(foreground.hex(), "#f6f3e8", "no ivy-current-match foreground: default text color");

    fn luminance(color: omashu_emacs::theme::Rgb) -> f64 {
        let channel = |value: u8| {
            let c = f64::from(value) / 255.0;
            if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * channel(color.0) + 0.7152 * channel(color.1) + 0.0722 * channel(color.2)
    }
    let (light, dark) = {
        let (a, b) = (luminance(foreground), luminance(background));
        if a > b { (a, b) } else { (b, a) }
    };
    let contrast = (light + 0.05) / (dark + 0.05);
    assert!(contrast >= 4.5, "selected candidate contrast {contrast:.2}:1 is below WCAG AA 4.5:1");
}
