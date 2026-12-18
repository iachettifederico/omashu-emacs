//! S5 replay: snippets are loaded only from fixture directories, never the user's home.
use std::{fs, path::Path};
use my_emacs::{buffer::Buffer, editor::Editor, keys::Key};
use tempfile::tempdir;

fn press(editor: &mut Editor, keys: &str) { for key in keys.split_whitespace() { editor.handle_key(key.parse::<Key>().unwrap()); } }
fn write(path: &Path, text: &str) { fs::create_dir_all(path.parent().unwrap()).unwrap(); fs::write(path, text).unwrap(); }
fn setup() -> (tempfile::TempDir, Editor) {
    let temp = tempdir().unwrap(); let snippets = temp.path().join("snippets");
    write(&snippets.join("ruby-ts-mode/declarations/def.yasnippet"), "# key: def\n# name: def\n# --\ndef ${1:method_name}\n  $0\nend");
    write(&snippets.join("ruby-ts-mode/blocks/do.yasnippet"), "# key: do\n# name: do\n# --\ndo |${1:$(downcase yas-text)}|\n  $0\n  end");
    write(&snippets.join("ruby-ts-mode/cf.yasnippet"), "# key: cf\n# name: Camel Case File Name\n# --\n`(capitalize (file-name-nondirectory (file-name-sans-extension (buffer-file-name))))`");
    write(&snippets.join("ruby-ts-mode/tests/class test.yasnippet"), "# key: ct\n# name: class test\n# --\nclass `(jeg2/camelize (buffer-name (current-buffer)))` < MiniTest::Unit::TestCase\n  $0\nend");
    write(&snippets.join("ruby-ts-mode/.yas-parents"), "fundamental-mode\n");
    write(&snippets.join("text-mode/.yas-parents"), "fundamental-mode\n");
    write(&snippets.join("fundamental-mode/lorem.yasnippet"), "# key: lorem\n# name: Lorem ipsum\n# --\nLorem ipsum");
    write(&snippets.join("fundamental-mode/shebang.yasnippet"), "# key: shebang\n# name: Shebang Line\n# --\n#!${1:`(yas/choose-value '(\"/usr/bin/env ruby\" \"/bin/bash\" \"/bin/sh\"))`}\n$0");
    let mut editor = Editor::new(Buffer::new()).unwrap(); editor.set_current_mode_name("ruby-ts-mode");
    editor.eval_result(&format!("Editor.set_default(:snippets_config_dir, {:?}); Editor.set_default(:snippets_fallback_dir, {:?})", snippets.display().to_string(), temp.path().join("none").display().to_string()), "snippets-test.rb").unwrap();
    (temp, editor)
}
#[test] fn replay_expand_fields_mirrors_navigation_and_tab_fallthrough() {
    let (_temp, mut editor) = setup(); editor.insert_current_text("def"); press(&mut editor, "<backtab>"); assert_eq!(editor.buffer().contents(), "def method_name\n  \nend"); assert_eq!(editor.snippet_active_field(), Some(1));
    press(&mut editor, "g r e e t"); assert_eq!(editor.buffer().contents(), "def greet\n  \nend"); press(&mut editor, "TAB"); assert!(!editor.snippet_active()); assert_eq!(editor.buffer().point_char_index(), 11); press(&mut editor, "TAB"); assert!(!editor.snippet_active(), "TAB after exit follows the ordinary editor binding");
}
#[test] fn replay_transform_expression_parents_insert_and_void_function() {
    let (_temp, mut editor) = setup(); editor.insert_current_text("do"); press(&mut editor, "<backtab>"); press(&mut editor, "a b c"); assert_eq!(editor.buffer().contents(), "do |abc|\n  \n  end");
    editor.erase_current_buffer().unwrap(); editor.insert_current_text("lorem"); press(&mut editor, "<backtab>"); assert_eq!(editor.buffer().contents(), "Lorem ipsum");
    editor.erase_current_buffer().unwrap(); editor.insert_current_text("ct"); press(&mut editor, "<backtab>"); assert!(editor.buffer().contents().contains("Symbol’s function definition is void: jeg2/camelize"));
    press(&mut editor, "C-<tab>"); assert!(editor.minibuffer().unwrap().display_prompt.ends_with("Choose a snippet: "));
}
#[test] fn parser_headers_and_elisp_subset_are_individually_covered() {
    use my_emacs::elisp_subset::{evaluate_value, Context};
    let context = Context { file_name: Some("<PROJECT>/app/models/user_profile.rb"), buffer_name: "user_profile.rb", yas_text: "HELLO@" };
    for expression in ["(buffer-file-name)", "(buffer-name (current-buffer))", "(file-name-nondirectory (buffer-file-name))", "(file-name-sans-extension (buffer-file-name))", "(downcase yas-text)", "(capitalize \"user_profile\")", "(replace-regexp-in-string \"\\@\" \"\" yas-text)", "(length yas-text)", "(> (length yas-text) 1)", "(if (> (length yas-text) 1) \"yes\" \"no\")", "(let ((x \"yes\")) x)", "(or nil \"yes\")", "yas-text", "text"] { assert!(evaluate_value(expression, &context).is_ok(), "{expression}"); }
}
