//! The recorded `doom-ir-black` face palette used by the renderer.
//!
//! Tree-sitter capture names are deliberately mapped here rather than in the
//! grammar queries.  The table follows the standard capture vocabulary:
//! `keyword*`, `string*`, `comment*`, `type*`, `punctuation.*` use their
//! corresponding font-lock faces; documentation comments use doc-face;
//! definitions use function-name while `.call` uses function-call; variables
//! are uses except parameters (bindings); HTML tags are function names and
//! attributes are property names.  A dotted capture retries its first segment,
//! then uses `default`.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub fn hex(self) -> String { format!("#{:02x}{:02x}{:02x}", self.0, self.1, self.2) }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Face {
    pub foreground: Rgb,
    pub background: Option<Rgb>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}

#[derive(Clone, Debug)]
pub struct Theme {
    faces: Vec<(String, Face)>,
}

impl Theme {
    /// Loads the fixture into the executable at compile time, never at runtime.
    pub fn load() -> Self {
        let json = include_str!("../fixtures/theme.json");
        let magit_json = include_str!("../fixtures/magit-faces.json");
        let names = [
            "default", "cursor", "region", "highlight", "hl-line", "mode-line", "mode-line-inactive",
            "show-paren-match", "vertical-border", "minibuffer-prompt", "line-number", "line-number-current-line", "font-lock-keyword-face", "font-lock-string-face",
            "font-lock-doc-face", "font-lock-comment-face", "font-lock-preprocessor-face", "font-lock-function-name-face",
            "font-lock-function-call-face", "font-lock-variable-name-face", "font-lock-variable-use-face",
            "font-lock-type-face", "font-lock-constant-face", "font-lock-builtin-face", "font-lock-number-face",
            "font-lock-operator-face", "font-lock-property-name-face", "font-lock-property-use-face",
            "font-lock-punctuation-face", "font-lock-bracket-face", "font-lock-delimiter-face", "font-lock-escape-face",
            "ivy-current-match",
            "markdown-header-face-1", "markdown-header-face-2", "markdown-header-face-3", "markdown-header-face-4", "markdown-header-face-5", "markdown-header-face-6",
            "markdown-header-delimiter-face", "markdown-markup-face", "markdown-list-face", "markdown-blockquote-face", "markdown-code-face", "markdown-inline-code-face", "markdown-pre-face", "markdown-url-face", "markdown-plain-url-face", "markdown-link-face", "markdown-reference-face", "markdown-link-title-face", "markdown-italic-face", "markdown-bold-face", "markdown-language-keyword-face", "web-mode-block-delimiter-face",
            "diredfl-dir-name", "diredfl-file-name", "diredfl-symlink", "diredfl-exec-priv",
            "diredfl-read-priv", "diredfl-write-priv", "diredfl-dir-heading", "diredfl-ignored-file-name",
            "diredfl-flag-mark", "diredfl-deletion", "diredfl-dir-priv", "diredfl-no-priv",
            "diredfl-number", "diredfl-date-time",
        ];
        let default = parse_face(json, "default", None).expect("theme fixture has default face");
        let show_paren = include_str!("../fixtures/interface-tweaks.json");
        let mut faces = names.into_iter().map(|name| {
            let fixture = if name == "show-paren-match" { show_paren } else { json };
            let recorded_name = if name == "show-paren-match" { "show_paren_face" } else { name };
            (name.to_owned(), parse_face(fixture, recorded_name, Some(default.foreground)).expect("theme fixture has listed face"))
        }).collect::<Vec<_>>();
        // doom-one has no yas-field-highlight-face override; yasnippet's default
        // inherits region, so preserve the recorded region colors for active fields.
        let yas_field_highlight = faces.iter().find(|(name, _)| name == "region").expect("theme fixture has region").1.clone();
        faces.push(("yas-field-highlight-face".into(), yas_field_highlight));
        // `hover-m15.json` records eldoc-box-body as unspecified (therefore
        // inherited from default) and eldoc-box-border as a white background.
        faces.push(("eldoc-box-body".into(), default.clone()));
        faces.push(("eldoc-box-border".into(), Face { foreground: default.foreground, background: Some(Rgb(0xff, 0xff, 0xff)), bold: false, italic: false, underline: false }));
        let magit_names = [
            "error", "git-commit-comment-action", "git-commit-comment-branch-local", "git-commit-comment-file", "git-commit-comment-heading", "git-commit-summary", "git-rebase-action", "git-rebase-comment-hash", "git-rebase-comment-heading", "git-rebase-description", "git-rebase-hash", "help-key-binding",
            "magit-branch-current", "magit-branch-local", "magit-branch-remote", "magit-branch-remote-head", "magit-diff-added", "magit-diff-added-highlight", "magit-diff-context", "magit-diff-context-highlight", "magit-diff-file-heading", "magit-diff-hunk-heading", "magit-diff-revision-summary", "magit-diffstat-added", "magit-filename", "magit-hash", "magit-head", "magit-section-child-count", "magit-section-heading", "magit-sequence-head", "magit-sequence-part", "magit-tag",
            "transient-argument", "transient-delimiter", "transient-heading", "transient-inactive-argument", "transient-inactive-value", "transient-inapt-suffix", "transient-key-exit", "transient-key-noop", "transient-key-stack", "transient-key-stay", "transient-value",
        ];
        faces.extend(magit_names.into_iter().map(|name| (name.to_owned(), parse_face(magit_json, name, Some(default.foreground)).or_else(|| parse_face(magit_json, &format!("({name})"), Some(default.foreground))).unwrap_or_else(|| panic!("Magit fixture has listed face {name}")))));
        faces.push(("magit-branch-upstream".into(), parse_face(magit_json, "(magit-branch-upstream magit-branch-remote)", Some(default.foreground)).expect("Magit fixture has upstream composite")));
        // multiple-cursors records this face separately from the regular theme.
        // Its metadata leaves colors unspecified, so Emacs's inverse-video cursor
        // resolves by swapping the recorded default face rather than a hard-coded palette.
        faces.push(("mc/cursor-face".into(), parse_mc_cursor_face(include_str!("../fixtures/multiple-cursors.json"), default)));
        // Org faces inherit from Doom One's semantic palette.  Batch Emacs cannot
        // resolve those inheritances (M16 L8), so keep this explicit mapping.
        for (name, foreground, bold, italic, underline) in [
            ("org-level-1", Rgb(0xa9, 0xa1, 0xe1), true, false, false), ("org-level-2", Rgb(0x51, 0xaf, 0xef), true, false, false),
            ("org-level-3", Rgb(0x98, 0xbe, 0x65), true, false, false), ("org-level-4", Rgb(0xec, 0xbe, 0x7b), true, false, false),
            ("org-level-5", Rgb(0xc6, 0x78, 0xdd), true, false, false), ("org-level-6", Rgb(0x46, 0xd9, 0xff), true, false, false),
            ("org-level-7", Rgb(0xda, 0x85, 0x48), true, false, false), ("org-level-8", Rgb(0x4d, 0xb5, 0xbd), true, false, false),
            ("org-todo", Rgb(0xff, 0x6c, 0x6b), true, false, false), ("org-done", Rgb(0x98, 0xbe, 0x65), true, false, false),
            ("org-tag", Rgb(0x5b, 0x62, 0x68), false, false, false), ("org-priority", Rgb(0xff, 0x6c, 0x6b), true, false, false),
            ("org-link", Rgb(0x51, 0xaf, 0xef), false, false, true), ("org-document-title", Rgb(0xa9, 0xa1, 0xe1), true, false, false),
            ("org-document-info", Rgb(0x5b, 0x62, 0x68), false, false, false), ("org-document-info-keyword", Rgb(0x5b, 0x62, 0x68), false, false, false),
            ("org-block", Rgb(0xbb, 0xc2, 0xcf), false, false, false), ("org-block-begin-line", Rgb(0x5b, 0x62, 0x68), false, false, false),
            ("org-block-end-line", Rgb(0x5b, 0x62, 0x68), false, false, false), ("org-table", Rgb(0x98, 0xbe, 0x65), false, false, false),
            ("org-list-dt", Rgb(0xc6, 0x78, 0xdd), true, false, false), ("org-checkbox", Rgb(0x5b, 0x62, 0x68), false, false, false),
            ("org-code", Rgb(0x98, 0xbe, 0x65), false, false, false), ("org-verbatim", Rgb(0x98, 0xbe, 0x65), false, false, false),
            ("org-quote", Rgb(0xbb, 0xc2, 0xcf), false, true, false), ("org-headline-done", Rgb(0x98, 0xbe, 0x65), false, false, false),
            ("org-table-row", Rgb(0x98, 0xbe, 0x65), false, false, false),
            // org-modern's boxed labels use these colors and backgrounds; the text
            // renderer has no border primitive, so boxes deliberately omit borders.
            ("org-modern-label", Rgb(0xbb, 0xc2, 0xcf), false, false, false), ("org-modern-tag", Rgb(0x5b, 0x62, 0x68), false, false, false),
            ("org-modern-todo", Rgb(0xff, 0x6c, 0x6b), true, false, false), ("org-modern-done", Rgb(0x98, 0xbe, 0x65), true, false, false),
            ("org-modern-priority", Rgb(0xff, 0x6c, 0x6b), true, false, false), ("org-modern-date-active", Rgb(0x51, 0xaf, 0xef), false, false, false),
            ("org-modern-block-name", Rgb(0x5b, 0x62, 0x68), false, false, false), ("org-modern-horizontal-rule", Rgb(0x5b, 0x62, 0x68), false, false, false),
            ("org-modern-table", Rgb(0x98, 0xbe, 0x65), false, false, false),
            ("bold", Rgb(0xbb, 0xc2, 0xcf), true, false, false), ("italic", Rgb(0xbb, 0xc2, 0xcf), false, true, false),
            ("underline", Rgb(0xbb, 0xc2, 0xcf), false, false, true),
        ] { faces.push((name.into(), Face { foreground, background: None, bold, italic, underline })); }
        // Org's source-body faces inherit Doom One's semantic palette as well.
        // Keep their names stable for the S4 injection layer while resolving the
        // recorded S1 combinations against the same palette as their outer block.
        for (name, foreground) in [
            ("font-lock-builtin-face", Rgb(0xc6, 0x78, 0xdd)),
            ("font-lock-constant-face", Rgb(0xa9, 0xa1, 0xe1)),
            ("font-lock-string-face", Rgb(0x98, 0xbe, 0x65)),
        ] {
            let (_, face) = faces.iter_mut().find(|(face_name, _)| face_name == name).expect("theme fixture has Org source face");
            face.foreground = foreground;
        }
        Self { faces }
    }

    /// Background and text color of the selected minibuffer candidate: the theme's
    /// `ivy-current-match` (the user's completion is ivy-style), falling back to `highlight`
    /// with its own foreground so the text always contrasts with the bar (syntax-m5 L6).
    pub fn candidate_selection(&self) -> (Rgb, Rgb) {
        let ivy = self.face("ivy-current-match");
        match ivy.background {
            Some(background) => (background, ivy.foreground),
            None => {
                let highlight = self.face("highlight");
                (highlight.background.unwrap_or(ivy.foreground), highlight.foreground)
            }
        }
    }

    /// Indentation guides are a pre-blended solid fill: line-number foreground at
    /// 35% over the default background, or 70% for the block containing point.
    pub fn indent_bar_color(&self, current: bool) -> Rgb {
        let foreground = self.face("line-number").foreground;
        let background = self.face("default").background.expect("default has background");
        let opacity = if current { 0.70 } else { 0.35 };
        let blend = |foreground: u8, background: u8| (background as f32 + (foreground as f32 - background as f32) * opacity).round() as u8;
        Rgb(blend(foreground.0, background.0), blend(foreground.1, background.1), blend(foreground.2, background.2))
    }

    pub fn face(&self, name: &str) -> &Face {
        self.faces.iter().find(|(face_name, _)| face_name == name)
            .map(|(_, face)| face)
            .or_else(|| self.faces.iter().find(|(face_name, _)| face_name == "default").map(|(_, face)| face))
            .expect("theme always has default face")
    }
}

fn parse_mc_cursor_face(json: &str, default: Face) -> Face {
    let key = "\"cursor_face\": {";
    let object = json.find(key).and_then(|start| {
        let start = start + key.len();
        json[start..].find("\n    }").map(|end| &json[start..start + end])
    }).unwrap_or("");
    Face {
        foreground: parse_color(object, "foreground").or(default.background).unwrap_or(default.foreground),
        background: Some(parse_color(object, "background").unwrap_or(default.foreground)),
        bold: field_value(object, "weight") == Some("bold"),
        italic: field_value(object, "slant") == Some("italic"),
        underline: field_value(object, "underline").is_some(),
    }
}

fn parse_face(json: &str, name: &str, fallback_foreground: Option<Rgb>) -> Option<Face> {
    let keyed = format!("\"{name}\": {{");
    let recorded = format!("\"face\": \"{name}\"");
    let start = json.find(&keyed).map(|start| start + keyed.len())
        .or_else(|| json.find(&recorded).and_then(|start| json[..start].rfind('{').map(|offset| offset + 1)))?;
    let object = &json[start..json[start..].find("\n    }")? + start];
    let foreground = parse_color(object, "foreground").or(fallback_foreground)?;
    Some(Face {
        foreground,
        background: parse_color(object, "background"),
        bold: field_value(object, "weight") == Some("bold"),
        italic: field_value(object, "slant") == Some("italic"),
        underline: field_value(object, "underline").is_some(),
    })
}

fn field_value<'a>(object: &'a str, field: &str) -> Option<&'a str> {
    let marker = format!("\"{field}\": ");
    let value = object[object.find(&marker)? + marker.len()..].trim_start();
    if value.starts_with("null") { return None; }
    let value = value.strip_prefix('"')?;
    value.split('"').next()
}

fn parse_color(object: &str, field: &str) -> Option<Rgb> {
    let value = field_value(object, field)?;
    match value {
        "white" => Some(Rgb(0xff, 0xff, 0xff)),
        "LightBlue" => Some(Rgb(0xad, 0xd8, 0xe6)),
        "grey19" => Some(Rgb(48, 48, 48)),
        "grey30" => Some(Rgb(77, 77, 77)),
        _ => {
            let hex = value.strip_prefix('#')?;
            Some(Rgb(u8::from_str_radix(&hex[0..2], 16).ok()?, u8::from_str_radix(&hex[2..4], 16).ok()?, u8::from_str_radix(&hex[4..6], 16).ok()?))
        }
    }
}

/// Maps a syntax capture to the recorded Emacs face.  Injection layers prefix
/// captures as `language:capture`; unprefixed captures retain the M5 mapping.
/// Maps Marginalia's semantic faces onto the recorded theme palette.
pub fn marginalia_face(face: &str) -> &'static str {
    match face {
        "marginalia-key" => "font-lock-keyword-face",
        "marginalia-documentation" => "font-lock-doc-face",
        "marginalia-file-priv-read" => "diredfl-read-priv",
        "marginalia-file-priv-write" => "diredfl-write-priv",
        "marginalia-file-priv-no" => "diredfl-no-priv",
        "marginalia-size" => "diredfl-number",
        "marginalia-date" => "diredfl-date-time",
        "marginalia-modified" => "font-lock-keyword-face",
        "marginalia-mode" => "font-lock-type-face",
        "marginalia-file-name" => "diredfl-file-name",
        _ => "default",
    }
}

pub fn capture_face(capture: &str) -> &'static str {
    if let Some(face) = match capture {
        "org-level-1" => Some("org-level-1"), "org-level-2" => Some("org-level-2"), "org-level-3" => Some("org-level-3"), "org-level-4" => Some("org-level-4"),
        "org-block" => Some("org-block"), "org-block-begin-line" => Some("org-block-begin-line"), "org-block-end-line" => Some("org-block-end-line"),
        "org-document-title" => Some("org-document-title"), "org-document-info" => Some("org-document-info"), "org-document-info-keyword" => Some("org-document-info-keyword"),
        "org-link" => Some("org-link"), "org-table" => Some("org-table"), "org-quote" => Some("org-quote"),
        "org-modern-label" => Some("org-modern-label"), "org-modern-tag" => Some("org-modern-tag"), "org-modern-todo" => Some("org-modern-todo"), "org-modern-done" => Some("org-modern-done"),
        "org-modern-priority" => Some("org-modern-priority"), "org-modern-date-active" => Some("org-modern-date-active"), "org-modern-block-name" => Some("org-modern-block-name"),
        "org-modern-horizontal-rule" => Some("org-modern-horizontal-rule"), "org-modern-table" => Some("org-modern-table"),
        "(org-list-dt)" => Some("org-list-dt"), "(org-checkbox)" => Some("org-checkbox"), "(org-code)" => Some("org-code"), "(org-verbatim)" => Some("org-verbatim"), _ => None,
    } { return face; }
    match capture.split_once(':') {
        Some((language, capture)) => capture_face_for_language(language, capture),
        None => shared_capture_face(capture),
    }
}

/// Per-language mapping for captures emitted by injection layers.
pub fn capture_face_for_language(language: &str, capture: &str) -> &'static str {
    match language {
        "markdown" => match capture {
            "text.title.1" => "markdown-header-face-1", "text.title.2" => "markdown-header-face-2",
            "text.title.3" => "markdown-header-face-3", "text.title.4" => "markdown-header-face-4",
            "text.title.5" => "markdown-header-face-5", "text.title.6" => "markdown-header-face-6",
            name if name.starts_with("heading.marker") => "markdown-header-delimiter-face",
            "list.marker" => "markdown-list-face", "blockquote.marker" => "markdown-blockquote-face",
            "text.literal.block" => "markdown-pre-face", "text.literal.inline" => "markdown-inline-code-face",
            "text.uri" => "markdown-url-face", "text.reference" => "markdown-link-face", "link.title" => "markdown-link-title-face",
            "text.emphasis" => "markdown-italic-face", "text.strong" => "markdown-bold-face",
            "string.escape" | "punctuation.special" | "punctuation.delimiter" => "markdown-markup-face",
            _ => "default",
        },
        "erb" => match capture { "keyword" => "web-mode-block-delimiter-face", "comment" => "font-lock-comment-face", _ => "default" },
        // HTML and Ruby injections deliberately retain the existing shared faces.
        "html" | "ruby" => shared_capture_face(capture),
        _ => shared_capture_face(capture),
    }
}

fn shared_capture_face(capture: &str) -> &'static str {
    let direct = match capture {
        "comment.documentation" | "comment.doc" => Some("font-lock-doc-face"),
        "function.call" | "function.method.call" | "method.call" => Some("font-lock-function-call-face"),
        "function" | "function.method" | "method" => Some("font-lock-function-name-face"),
        "constant" | "constant.builtin" | "boolean" => Some("font-lock-constant-face"),
        "number" => Some("font-lock-number-face"),
        "variable.builtin" => Some("font-lock-builtin-face"),
        "variable.parameter" => Some("font-lock-variable-name-face"),
        "variable" => Some("font-lock-variable-use-face"),
        "property" => Some("font-lock-property-use-face"),
        "operator" => Some("font-lock-operator-face"),
        "punctuation.bracket" => Some("font-lock-bracket-face"),
        "punctuation.delimiter" => Some("font-lock-delimiter-face"),
        "escape" => Some("font-lock-escape-face"),
        "tag" => Some("font-lock-function-name-face"),
        "attribute" => Some("font-lock-property-name-face"),
        _ if capture.starts_with("keyword") => Some("font-lock-keyword-face"),
        _ if capture.starts_with("string") => Some("font-lock-string-face"),
        _ if capture.starts_with("comment") => Some("font-lock-comment-face"),
        _ if capture.starts_with("type") => Some("font-lock-type-face"),
        _ if capture.starts_with("punctuation") => Some("font-lock-punctuation-face"),
        _ => None,
    };
    direct.or_else(|| capture.split_once('.').and_then(|(prefix, _)| match prefix {
        "keyword" => Some("font-lock-keyword-face"), "string" => Some("font-lock-string-face"),
        "comment" => Some("font-lock-comment-face"), "type" => Some("font-lock-type-face"),
        "punctuation" => Some("font-lock-punctuation-face"), _ => None,
    })).unwrap_or("default")
}
