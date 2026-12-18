use std::{cell::RefCell, rc::Rc, str::FromStr};

use omashu_emacs::{
    buffer::Buffer,
    editor::Editor,
    keys::{Key, KeyBase},
};

fn key(notation: &str) -> Key {
    Key::from_str(notation).expect("valid key notation")
}

fn press(editor: &mut Editor, sequence: &str) {
    for notation in sequence.split(' ') {
        editor.handle_key(key(notation));
    }
}

fn type_text(editor: &mut Editor, text: &str) {
    for character in text.chars() {
        editor.handle_key(Key::named(KeyBase::Char(character)));
    }
}

fn buffer_text(editor: &Editor) -> String {
    (0..editor.buffer().line_count())
        .filter_map(|line| editor.buffer().line_text(line))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn read_string_edits_its_own_line_and_resumes_ruby() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.eval(
        "Editor.command(:ask) { Editor.insert(Editor.read_string('Name: ')) }\nEditor.bind('C-c a', :ask)",
        "test.rb",
    );
    press(&mut editor, "C-c a");
    assert_eq!(editor.minibuffer().unwrap().display_prompt, "Name: ");
    type_text(&mut editor, "abc");
    press(&mut editor, "DEL C-a");
    type_text(&mut editor, "z");
    press(&mut editor, "RET");
    assert_eq!(buffer_text(&editor), "zab");
    assert!(editor.minibuffer().is_none());
}

#[test]
fn completion_uses_engine_display_selection_and_acceptance() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.eval(
        "Editor.command(:pick) { Editor.insert(Editor.completing_read('Pick: ', ['find-file', 'find-file-other-window', 'describe-function'])) }\nEditor.bind('C-c p', :pick)",
        "test.rb",
    );
    press(&mut editor, "C-c p");
    type_text(&mut editor, "fi");
    let view = editor.minibuffer().unwrap();
    assert_eq!(view.display_prompt, "2    Pick: fi");
    assert_eq!(view.candidates.len(), 2);
    assert!(view.candidates[0].selected);
    press(&mut editor, "C-n RET");
    assert_eq!(buffer_text(&editor), "find-file-other-window");

    press(&mut editor, "C-c p");
    type_text(&mut editor, "fi");
    press(&mut editor, "TAB RET");
    assert_eq!(buffer_text(&editor), "find-file-other-windowfind-file");
}

#[test]
fn completion_accepts_typed_input_when_nothing_matches() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.eval(
        "Editor.command(:pick) { Editor.insert(Editor.completing_read('Pick: ', ['find-file'])) }\nEditor.bind('C-c p', :pick)",
        "test.rb",
    );
    press(&mut editor, "C-c p");
    type_text(&mut editor, "zzz");
    press(&mut editor, "RET");
    assert_eq!(buffer_text(&editor), "zzz");
}

#[test]
fn quit_raises_or_can_be_rescued_and_buffer_keys_are_swallowed() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.eval(
        "Editor.command(:ask) { begin; Editor.read_string('Name: '); rescue Editor::Quit; Editor.insert('rescued'); end }\nEditor.bind('C-c a', :ask)",
        "test.rb",
    );
    press(&mut editor, "C-c a");
    press(&mut editor, "C-f C-g");
    assert_eq!(buffer_text(&editor), "rescued");

    editor.eval("Editor.command(:unrescued) { Editor.read_string('Again: ') }\nEditor.bind('C-c u', :unrescued)", "test.rb");
    press(&mut editor, "C-c u C-g");
    assert_eq!(editor.echo_message(), "Quit");
}

#[test]
fn yes_or_no_reasks_and_waiting_fiber_survives_gc() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.eval(
        "Editor.command(:ask) { Editor.insert(Editor.y_or_n_p('Really?') ? 'yes' : 'no') }\nEditor.bind('C-c y', :ask)",
        "test.rb",
    );
    press(&mut editor, "C-c y");
    assert_eq!(editor.minibuffer().unwrap().display_prompt, "Really? (y or n) ");
    editor.full_gc();
    type_text(&mut editor, "x");
    assert_eq!(editor.echo_message(), "Please answer y or n");
    type_text(&mut editor, "y");
    assert_eq!(buffer_text(&editor), "yes");

    press(&mut editor, "C-c y");
    type_text(&mut editor, "n");
    assert_eq!(buffer_text(&editor), "yesno");
}

#[test]
fn nested_minibuffer_command_is_rejected_without_losing_the_waiter() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.eval("Editor.command(:first) { Editor.insert(Editor.read_string('First: ')) }\nEditor.command(:nested) { Editor.read_string('Nested: ') }\nEditor.bind('C-c f', :first)", "test.rb");
    press(&mut editor, "C-c f");
    editor.eval("Editor.__run('nested')", "test.rb");
    assert_eq!(editor.echo_message(), "RuntimeError: Command attempted to use minibuffer while in minibuffer");
    type_text(&mut editor, "kept");
    press(&mut editor, "RET");
    assert_eq!(buffer_text(&editor), "kept");
}

#[test]
fn rust_read_callback_runs_after_the_minibuffer_closes() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    let answer = Rc::new(RefCell::new(None));
    let recorded = Rc::clone(&answer);
    editor.read("Value: ", omashu_emacs::minibuffer::MinibufferKind::String, move |_editor, value| *recorded.borrow_mut() = value);
    type_text(&mut editor, "ok");
    press(&mut editor, "RET");
    assert_eq!(*answer.borrow(), Some("ok".to_owned()));
}
