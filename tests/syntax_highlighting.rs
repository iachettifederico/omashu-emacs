use std::path::Path;

use omashu_emacs::{buffer::Buffer, syntax::{language_for_path, Language}};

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
        ("README.md", Some(Language::Markdown)),
        ("notes.markdown", Some(Language::Markdown)),
        ("view.html.erb", Some(Language::Erb)),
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
fn markdown_and_erb_layers_produce_expected_public_spans() {
    let markdown = buffer("README.md", "# One\n## Two\n- item\n**bold** *italic* `code` [text](url)\n```ruby\nputs :ok\n```\n").highlights(0, usize::MAX);
    for (line, start, end, capture) in [
        (0, 0, 1, "markdown:heading.marker.1"),
        (0, 2, 5, "markdown:text.title.1"),
        (1, 0, 2, "markdown:heading.marker.2"),
        (1, 3, 6, "markdown:text.title.2"),
        (2, 0, 2, "markdown:list.marker"),
        (3, 2, 6, "markdown:text.strong"),
        (3, 10, 16, "markdown:text.emphasis"),
        (3, 19, 23, "markdown:text.literal.inline"),
        (3, 32, 35, "markdown:text.uri"),
        (4, 0, 3, "markdown:punctuation.delimiter"),
        (5, 0, 9, "markdown:text.literal.block"),
    ] {
        assert!(has_span(&markdown, line, start, end, capture), "Markdown {line}:{start}..{end} {capture}: {markdown:?}");
    }

    let erb = buffer("view.html.erb", "<p class=\"x\"><%= user.name %></p>\n<% if ok %>\n<% end %>").highlights(0, usize::MAX);
    for (line, start, end, capture) in [
        (0, 1, 2, "html:tag"),
        (0, 3, 8, "html:attribute"),
        (0, 13, 16, "erb:keyword"),
        (0, 17, 21, "ruby:function.method"),
        (0, 22, 26, "ruby:function.method"),
        (1, 0, 2, "erb:keyword"),
        (1, 3, 5, "ruby:keyword"),
        (2, 0, 2, "erb:keyword"),
        (2, 3, 6, "ruby:keyword"),
    ] {
        assert!(has_span(&erb, line, start, end, capture), "ERB {line}:{start}..{end} {capture}: {erb:?}");
    }

    let no_tags = buffer("plain.html.erb", "<p class=\"x\">plain</p>").highlights(0, 1);
    assert!(has_span(&no_tags, 0, 1, 2, "html:tag"), "{no_tags:?}");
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
