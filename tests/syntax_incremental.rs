use omashu_emacs::{buffer::Buffer, editor::Editor, keys::{Key, KeyBase}};

fn ruby_buffer(source: &str) -> Buffer {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("sample.rb");
    std::fs::write(&path, source).unwrap();
    Buffer::open(&path).unwrap()
}

fn ruby_editor(source: &str) -> Editor {
    Editor::new(ruby_buffer(source)).unwrap()
}

fn fresh_highlights_named(name: &str, text: &str) -> Vec<(usize, usize, usize, String)> {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(name);
    std::fs::write(&path, text).unwrap();
    Buffer::open(&path).unwrap().highlights(0, usize::MAX)
}

fn fresh_highlights(text: &str) -> Vec<(usize, usize, usize, String)> {
    fresh_highlights_named("fresh.rb", text)
}

#[test]
fn markdown_incremental_emphasis_matches_a_fresh_parse_after_insert_and_delete() {
    let mut buffer = {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("notes.md");
        std::fs::write(&path, "word\n").unwrap();
        Buffer::open(&path).unwrap()
    };
    buffer.set_point(0).unwrap();
    buffer.insert_str("**");
    buffer.set_point(6).unwrap();
    buffer.insert_str("**");
    let emphasized = buffer.contents();
    assert_eq!(buffer.highlights(0, usize::MAX), fresh_highlights_named("fresh.md", &emphasized));
    buffer.delete_range(4, 6).unwrap();
    buffer.delete_range(0, 2).unwrap();
    let plain = buffer.contents();
    assert_eq!(buffer.highlights(0, usize::MAX), fresh_highlights_named("fresh.md", &plain));
}

#[test]
fn incremental_edits_match_a_fresh_parse_with_multibyte_prefixes() {
    let mut buffer = ruby_buffer("# é😀\ndef value\n  \"old\"\nend\n");
    buffer.set_point(7).unwrap();
    buffer.insert_str("!");
    buffer.delete_range(8, 18).unwrap();
    buffer.insert_str("def changed\n  ");

    let text = buffer.contents();
    assert_eq!(buffer.highlights(0, usize::MAX), fresh_highlights(&text));
}

#[test]
fn undo_restores_text_and_highlights() {
    let mut editor = ruby_editor("def foo\n  \"bar\"\nend\n");
    let text = editor.buffer().contents();
    let highlights = editor.buffer().highlights(0, usize::MAX);
    editor.handle_key(Key::named(KeyBase::Char('x')));
    editor.handle_key("C-/".parse().unwrap());
    assert_eq!(editor.buffer().contents(), text);
    assert_eq!(editor.buffer().highlights(0, usize::MAX), highlights);
}
