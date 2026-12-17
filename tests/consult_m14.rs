use std::{fs, process::Command};
use my_emacs::{buffer::Buffer, editor::Editor, keys::{Key, KeyBase}};
use tempfile::tempdir;
fn key(s: &str) -> Key { s.parse().unwrap() }
fn type_text(editor: &mut Editor, text: &str) { for c in text.chars() { editor.handle_key(Key::named(KeyBase::Char(c))); } }

#[test]
fn consult_buffer_previews_and_quit_restores_the_original_buffer() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.get_or_create_buffer("alpha"); editor.get_or_create_buffer("beta");
    editor.select_or_create_buffer("alpha");
    editor.handle_key(key("C-x")); editor.handle_key(key("b"));
    assert!(editor.minibuffer().unwrap().display_prompt.contains("Switch to: "));
    editor.handle_key(key("C-n"));
    editor.handle_key(key("C-g"));
    assert_eq!(editor.buffer().name(), "alpha");
}

#[test]
fn consult_find_and_ripgrep_use_the_project_root() {
    let temp = tempdir().unwrap(); let root = temp.path().join("project");
    fs::create_dir_all(root.join("nested")).unwrap();
    fs::write(root.join("README.md"), "readme\n").unwrap();
    fs::write(root.join("nested/needle.rs"), "fn needle() {}\n").unwrap();
    assert!(Command::new("git").args(["init", "-q"]).arg(&root).status().unwrap().success());
    let mut editor = Editor::new(Buffer::open(root.join("README.md")).unwrap()).unwrap();
    editor.handle_key(key("C-c")); editor.handle_key(key("f"));
    type_text(&mut editor, "needle");
    assert_eq!(editor.minibuffer().unwrap().candidates.iter().map(|c| c.text.as_str()).collect::<Vec<_>>(), ["nested/needle.rs"]);
    editor.handle_key(key("C-g"));
    editor.handle_key(key("C-c")); editor.handle_key(key("r"));
    assert!(editor.minibuffer().unwrap().display_prompt.contains("Ripgrep (Project project): #"));
}

#[test]
fn consult_imenu_uses_ruby_definition_labels_and_quit_restores_point() {
    let temp = tempdir().unwrap(); let path = temp.path().join("symbols.rb");
    fs::write(&path, "class Thing\n  def alpha\n  end\n  def beta\n  end\nend\n").unwrap();
    let mut editor = Editor::new(Buffer::open(path).unwrap()).unwrap();
    editor.handle_key(key("C-c")); editor.handle_key(key("m"));
    assert_eq!(editor.minibuffer().unwrap().candidates.iter().map(|c| c.text.as_str()).collect::<Vec<_>>(), ["Thing", "Thing#alpha", "Thing#beta"]);
    editor.handle_key(key("C-n")); editor.handle_key(key("C-n"));
    assert_eq!(editor.buffer().point().0, 3);
    editor.handle_key(key("RET"));
    assert_eq!(editor.buffer().point().0, 3, "RET keeps the selected definition's preview point");
}
