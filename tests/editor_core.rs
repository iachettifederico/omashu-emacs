use std::{fs, str::FromStr};

use omashu_emacs::{
    buffer::Buffer,
    editor::Editor,
    keys::{Key, KeyBase},
};
use tempfile::tempdir;

fn key(notation: &str) -> Key {
    Key::from_str(notation).expect("valid key notation")
}

fn text(editor: &Editor) -> String {
    (0..editor.buffer().line_count())
        .filter_map(|line| editor.buffer().line_text(line))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn init_command_binding_inserts_at_point() {
    let directory = tempdir().unwrap();
    let init = directory.path().join("init.rb");
    fs::write(
        &init,
        "Editor.command(:hello) { Editor.insert(\"hello\") }\nEditor.bind(\"C-c h\", :hello)\n",
    )
    .unwrap();
    let mut editor = Editor::new(Buffer::new()).unwrap();

    editor.load_init(&init);
    editor.handle_key(key("C-c"));
    editor.handle_key(key("h"));

    assert_eq!(text(&editor), "hello");
    assert_eq!(editor.buffer().point(), (0, 5));
}

#[test]
fn ruby_command_errors_are_echoed_and_the_editor_recovers() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.eval("Editor.command(:broken) { raise 'broken command' }\nEditor.bind('C-c b', :broken)", "test.rb");

    editor.handle_key(key("C-c"));
    editor.handle_key(key("b"));
    assert!(editor.echo_message().contains("broken command"), "{}", editor.echo_message());

    editor.handle_key(key("x"));
    assert_eq!(text(&editor), "x");
}

#[test]
fn init_errors_and_invalid_bindings_are_echoed_without_panicking() {
    let directory = tempdir().unwrap();
    let syntax_error = directory.path().join("syntax-error.rb");
    fs::write(&syntax_error, "Editor.command(:broken) {").unwrap();
    let missing = directory.path().join("missing.rb");
    let invalid_key = directory.path().join("invalid-key.rb");
    fs::write(&invalid_key, "Editor.bind('not a key', :hello)").unwrap();
    let mut editor = Editor::new(Buffer::new()).unwrap();

    editor.load_init(&syntax_error);
    assert!(!editor.echo_message().is_empty());
    editor.load_init(&missing);
    assert!(editor.echo_message().contains("missing.rb"), "{}", editor.echo_message());
    editor.load_init(&invalid_key);
    assert!(editor.echo_message().contains("invalid base key"), "{}", editor.echo_message());
}

#[test]
fn missing_default_init_is_silent() {
    let directory = tempdir().unwrap();
    let missing = directory.path().join("missing-default-init.rb");
    let mut editor = Editor::new(Buffer::new()).unwrap();

    editor.load_default_init(&missing);

    assert_eq!(editor.echo_message(), "");
}

#[test]
fn editing_echoes_and_builtin_save_work_end_to_end() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("saved.txt");
    let mut editor = Editor::new(Buffer::open(&path).unwrap()).unwrap();

    for character in "abc".chars() {
        editor.handle_key(Key::named(KeyBase::Char(character)));
    }
    editor.handle_key(Key::named(KeyBase::Return));
    editor.handle_key(Key::named(KeyBase::Backspace));
    editor.handle_key(Key::named(KeyBase::Left));
    editor.handle_key(Key::named(KeyBase::Right));
    assert_eq!(text(&editor), "abc");
    assert_eq!(editor.buffer().point(), (0, 3));

    editor.handle_key(key("C-x"));
    assert_eq!(editor.echo_message(), "C-x-");
    editor.handle_key(key("C-s"));
    assert_eq!(fs::read_to_string(&path).unwrap(), "abc");
    assert_eq!(editor.echo_message(), format!("Wrote {}", path.display()));

    editor.eval("Editor.command(:hello) { }\nEditor.bind('C-c h', :hello)", "test.rb");
    editor.handle_key(key("C-c"));
    editor.handle_key(key("z"));
    assert_eq!(editor.echo_message(), "C-c z is undefined");
}
