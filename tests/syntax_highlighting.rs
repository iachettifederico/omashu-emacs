use std::path::Path;

use my_emacs::{buffer::Buffer, syntax::{language_for_path, Language}};

#[test]
fn detects_every_supported_file_name_and_leaves_others_plain() {
    let cases = [
        ("example.rb", Some(Language::Ruby)),
        ("Gemfile", Some(Language::Ruby)),
        ("Rakefile", Some(Language::Ruby)),
        ("plugin.gemspec", Some(Language::Ruby)),
        ("tasks.rake", Some(Language::Ruby)),
        ("data.json", Some(Language::Json)),
        ("app.js", Some(Language::JavaScript)),
        ("component.jsx", Some(Language::JavaScript)),
        ("site.css", Some(Language::Css)),
        ("index.html", Some(Language::Html)),
        ("shell.nix", Some(Language::Nix)),
        ("config.yml", Some(Language::Yaml)),
        ("config.yaml", Some(Language::Yaml)),
        ("main.rs", Some(Language::Rust)),
        ("notes.txt", None),
    ];
    for (name, expected) in cases {
        assert_eq!(language_for_path(Path::new(name)), expected, "{name}");
    }
}

fn buffer(name: &str, text: &str) -> Buffer {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(name);
    std::fs::write(&path, text).unwrap();
    Buffer::open(&path).unwrap()
}

fn has_span(spans: &[(usize, usize, usize, String)], line: usize, start: usize, end: usize, capture: &str) -> bool {
    spans.iter().any(|span| span == &(line, start, end, capture.to_owned()))
}

#[test]
fn standard_queries_produce_expected_spans_for_each_language() {
    let cases = [
        ("sample.rb", "def foo; \"bar\"; end", 0, 0, 3, "keyword"),
        ("sample.json", "{\"name\": 1}", 0, 1, 7, "string"),
        ("sample.js", "function foo() { return 1; }", 0, 0, 8, "keyword"),
        ("sample.css", "body { color: red; }", 0, 0, 4, "tag"),
        ("sample.html", "<div class=\"x\">text</div>", 0, 1, 4, "tag"),
        ("sample.nix", "let x = 1; in x", 0, 0, 3, "keyword"),
        ("sample.yaml", "name: \"my-app\"", 0, 0, 4, "property"),
        ("sample.rs", "fn main() { let x = 1; }", 0, 0, 2, "keyword"),
    ];
    for (name, source, line, start, end, capture) in cases {
        let highlights = buffer(name, source).highlights(0, 1);
        assert!(has_span(&highlights, line, start, end, capture), "{name}: {highlights:?}");
    }
}
