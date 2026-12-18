//! Regression probes from the milestone 8 independent verify (odd/tasks/syntax-langs-m8.md L5).

use omashu_emacs::{buffer::Buffer, theme::capture_face};

fn open(name: &str, text: &str) -> Buffer {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    std::fs::write(&path, text).unwrap();
    Buffer::open(&path).unwrap()
}

#[test]
fn inline_link_title_uses_recorded_markdown_title_face() {
    let buffer = open("title.md", "[text](url \"title\")\n");
    let spans = buffer.highlights(0, 1);
    for col in 12..17 {
        let span = spans.iter().find(|s| s.0 == 0 && s.1 <= col && col < s.2).expect("title must be highlighted");
        assert_eq!(capture_face(&span.3), "markdown-link-title-face", "{spans:?}");
    }
}

#[test]
fn erb_layers_survive_empty_ranges_and_recreation() {
    let mut buffer = open("view.html.erb", "");
    for text in ["<%= user.name %>\n", "<p class=\"x\">é</p>\n", "<p><% if ok %>yes<% end %></p>\n", ""] {
        let end = buffer.contents().chars().count();
        buffer.delete_range(0, end).unwrap();
        buffer.insert_str(text);
        let fresh = open("fresh.html.erb", text);
        let before = buffer.contents();
        let expected = fresh.highlights(0, usize::MAX);
        assert_eq!(buffer.highlights(0, usize::MAX), expected);
        let visible = buffer.highlights(0, 1);
        assert!(visible.iter().all(|s| s.0 == 0));
        assert_eq!(buffer.highlights(0, usize::MAX), expected);
        assert_eq!(buffer.contents(), before);
    }
}
