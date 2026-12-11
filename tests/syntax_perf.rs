use std::time::{Duration, Instant};

use my_emacs::{buffer::Buffer, editor::Editor, keys::{Key, KeyBase}};

const EDIT_BOUND: Duration = Duration::from_secs(2);
const HIGHLIGHT_BOUND: Duration = Duration::from_millis(20);

fn ruby_editor(name: &str, source: String) -> Editor {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(name);
    std::fs::write(&path, source).unwrap();
    Editor::new(Buffer::open(&path).unwrap()).unwrap()
}

fn type_200(editor: &mut Editor) -> Duration {
    let start = Instant::now();
    for _ in 0..200 {
        editor.handle_key(Key::named(KeyBase::Char('x')));
    }
    start.elapsed()
}

fn nested_ruby_file(bytes: usize) -> String {
    let class = r##"  # realistic class body
  class Entry
    def render(prefix = "value", suffix = 1)
      "#{prefix}-#{suffix}"
    end
  end
"##;
    let group = format!("  module Group\n{}  end\n", class.repeat(200));
    let mut source = "module Outer\n".to_owned();
    while source.len() + group.len() + "end\n".len() <= bytes { source.push_str(&group); }
    source.push_str("end\n");
    source
}

fn top_level_classes(bytes: usize) -> String {
    let class = r##"class Entry
  def render(value = 1)
    "#{value}"
  end
end
"##;
    let mut source = String::new();
    while source.len() < bytes { source.push_str(class); }
    source
}

#[test]
fn nested_four_megabyte_ruby_typing_and_visible_highlights_stay_fast() {
    let mut editor = ruby_editor("nested.rb", nested_ruby_file(4 * 1024 * 1024));
    let edit_elapsed = type_200(&mut editor);
    assert!(edit_elapsed < EDIT_BOUND, "200 edits took {edit_elapsed:?}");

    let start = Instant::now();
    let spans = editor.buffer().highlights(0, 60);
    let highlight_elapsed = start.elapsed();
    eprintln!("syntax perf nested 4 MiB: edits={edit_elapsed:?}, highlights_60={highlight_elapsed:?}");
    assert!(!spans.is_empty());
    assert!(highlight_elapsed < HIGHLIGHT_BOUND, "60 visible lines took {highlight_elapsed:?}");
}

#[test]
fn top_level_two_hundred_kilobyte_ruby_typing_stays_fast() {
    let mut editor = ruby_editor("top-level.rb", top_level_classes(200 * 1024));
    let elapsed = type_200(&mut editor);
    eprintln!("syntax perf top-level 200 KiB: edits={elapsed:?}");
    assert!(elapsed < EDIT_BOUND, "200 edits took {elapsed:?}");
}

/// Flat top-level comment nodes are currently Tree-sitter's pathological case.
/// Keep this benchmark visible while synchronous parsing is retained; run it with --ignored.
#[test]
#[ignore = "documents flat top-level Ruby parse cost until background parsing exists"]
fn flat_four_megabyte_comment_lines_reports_per_edit_time() {
    let line = "# highlighted Ruby comment\n";
    let mut editor = ruby_editor("flat.rb", line.repeat(4 * 1024 * 1024 / line.len()));
    let elapsed = type_200(&mut editor);
    eprintln!("syntax perf flat 4 MiB comments: total={elapsed:?}, per_edit={:?}", elapsed / 200);
}
