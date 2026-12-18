use std::{fs, str::FromStr};

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::Key};

const RUBY_DEMO: &str = "# frozen_string_literal: true\n\nmodule Screencasts\n  # Renders an episode title.\n  class Episode < Base\n    attr_reader :title, :number\n\n    def initialize(title, number = 1)\n      @title = title\n      @number = number\n    end\n\n    def to_s\n      \"##{number}: #{title.upcase}\" if number.positive?\n    end\n  end\nend\n\nputs Screencasts::Episode.new(\"Ruby\", 42).to_s unless ENV[\"QUIET\"]\n";

fn editor_for(name: &str, contents: &str, needle: &str) -> (tempfile::TempDir, Editor) {
    let temporary = tempfile::tempdir().unwrap();
    let path = temporary.path().join(name);
    fs::write(&path, contents).unwrap();
    let mut buffer = Buffer::open(path).unwrap();
    buffer.set_point(contents.find(needle).unwrap()).unwrap();
    (temporary, Editor::new(buffer).unwrap())
}

fn expand(editor: &mut Editor) -> String {
    editor.handle_key(Key::from_str("H-e").unwrap());
    editor.buffer().region_text().unwrap()
}

fn contract(editor: &mut Editor) -> String {
    editor.handle_key(Key::from_str("H-E").unwrap());
    editor.buffer().region_text().unwrap_or_default()
}

#[test]
fn ruby_demo_expands_granularly_and_contracts_exactly() {
    // L7 line 9: identifier, statement, method body, and method delimiters.
    let (_temporary, mut editor) = editor_for("demo.rb", RUBY_DEMO, "title\n      @number");
    let initialize = [
        "title",
        "@title = title",
        "@title = title\n      @number = number",
        "def initialize(title, number = 1)\n      @title = title\n      @number = number\n    end",
    ];
    let mut initialize_steps = Vec::new();
    for expected in initialize { assert_eq!(expand(&mut editor), expected); initialize_steps.push(expected.to_owned()); }
    initialize_steps.extend(assert_strict_expansion_to_buffer(&mut editor));
    assert_contracts(&mut editor, &initialize_steps);

    // L7 line 14: call, interpolation, string content/string, line, then method.
    let (_temporary, mut editor) = editor_for("demo.rb", RUBY_DEMO, "upcase");
    let to_s = [
        "upcase",
        "title.upcase",
        "#{title.upcase}",
        "##{number}: #{title.upcase}",
        "\"##{number}: #{title.upcase}\"",
        "\"##{number}: #{title.upcase}\" if number.positive?",
        "def to_s\n      \"##{number}: #{title.upcase}\" if number.positive?\n    end",
    ];
    let mut to_s_steps = Vec::new();
    for expected in to_s { assert_eq!(expand(&mut editor), expected); to_s_steps.push(expected.to_owned()); }
    to_s_steps.extend(assert_strict_expansion_to_buffer(&mut editor));
    assert_contracts(&mut editor, &to_s_steps);
}

#[test]
fn rust_and_json_follow_the_same_tree_candidate_rule() {
    // Rust: identifier -> argument expression/content -> argument list -> call
    // -> statement -> block content -> block -> function.  The argument
    // expression is the delimiter-free content, so it is selected once.
    let (_temporary, mut rust) = editor_for("demo.rs", "fn render() {\n    let text = display(value + other);\n}\n", "value");
    for expected in ["value", "value + other", "(value + other)", "display(value + other)", "let text = display(value + other);", "\n    let text = display(value + other);\n", "{\n    let text = display(value + other);\n}", "fn render() {\n    let text = display(value + other);\n}"] {
        assert_eq!(expand(&mut rust), expected);
    }

    // JSON: string content -> string -> pair -> object content -> object.  The
    // object content equals the pair here, so that duplicate range is skipped.
    let (_temporary, mut json) = editor_for("demo.json", "{\"name\": \"value\"}", "value");
    for expected in ["value", "\"value\"", "\"name\": \"value\"", "{\"name\": \"value\"}"] {
        assert_eq!(expand(&mut json), expected);
    }
}

fn assert_strict_expansion_to_buffer(editor: &mut Editor) -> Vec<String> {
    let mut steps = Vec::new();
    let mut previous = editor.buffer().region_text().unwrap();
    loop {
        editor.handle_key(Key::from_str("H-e").unwrap());
        let Some(selected) = editor.buffer().region_text() else { break; };
        if selected == previous { break; }
        assert!(selected.chars().count() > previous.chars().count());
        previous = selected;
        steps.push(previous.clone());
        if previous == editor.buffer().contents() { break; }
    }
    assert_eq!(previous, editor.buffer().contents());
    steps
}

fn assert_contracts(editor: &mut Editor, steps: &[String]) {
    for expected in steps.iter().rev().skip(1) { assert_eq!(contract(editor), *expected); }
    editor.handle_key(Key::from_str("H-E").unwrap());
    assert!(editor.buffer().region_text().is_none());
}

// editing-essentials-m9 L9 (user): "in a trailing if/unless/etc if I'm higlighting the full condition, the
// next expansion should be the keyword instead of the entire line. It might be useful if I want to remove
// the entire condition" - the modifier clause (keyword through condition) comes before the line.
#[test]
fn trailing_modifier_condition_expands_to_keyword_clause_before_the_line() {
    let (_temporary, mut editor) = editor_for("demo.rb", RUBY_DEMO, "positive?");
    let steps = ["positive?", "number.positive?", "if number.positive?", "\"##{number}: #{title.upcase}\" if number.positive?"];
    let mut taken = Vec::new();
    for expected in steps { assert_eq!(expand(&mut editor), expected); taken.push(expected.to_owned()); }
    assert_contracts(&mut editor, &taken);

    let (_temporary, mut editor) = editor_for("demo.rb", RUBY_DEMO, "QUIET");
    let steps = ["QUIET", "\"QUIET\"", "ENV[\"QUIET\"]", "unless ENV[\"QUIET\"]"];
    for expected in steps { assert_eq!(expand(&mut editor), expected); }
}
