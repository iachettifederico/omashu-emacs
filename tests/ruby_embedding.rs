use omashu_emacs::ruby::Ruby;
use std::sync::{Arc, Mutex};

type Events = Arc<Mutex<Vec<(String, Vec<String>)>>>;
type HostCallback = dyn FnMut(&str, &[String]) -> Result<Option<String>, String>;

fn recording_host(events: Events) -> Box<HostCallback> {
    Box::new(move |name, args| {
        events
            .lock()
            .expect("events lock")
            .push((name.to_owned(), args.to_vec()));
        Ok(None)
    })
}

#[test]
fn eval_reports_results_errors_and_recovers() {
    let events = Arc::new(Mutex::new(Vec::new()));
    let mut ruby = Ruby::new(recording_host(events)).expect("Ruby initializes");

    assert_eq!(ruby.eval("1 + 2", "test.rb"), Ok("3".to_owned()));
    let error = ruby.eval("raise 'bad news'", "test.rb").expect_err("exception");
    assert!(error.contains("RuntimeError: bad news"), "{error}");
    assert!(ruby.eval("4 + 5", "test.rb").is_ok());
    assert!(ruby.eval("def", "test.rb").is_err());
}

#[test]
fn commands_bind_and_invoke_host() {
    let events = Arc::new(Mutex::new(Vec::new()));
    let mut ruby = Ruby::new(recording_host(Arc::clone(&events))).expect("Ruby initializes");

    ruby.eval(
        "Editor.command(:hello) { Editor.insert(\"hello\") }\nEditor.bind(\"C-c h\", :hello)",
        "init.rb",
    )
    .expect("config evaluates");
    assert_eq!(
        *events.lock().expect("events lock"),
        vec![
            // Editor.command registers the name with the host so M-x can list it.
            ("command".to_owned(), vec!["hello".to_owned()]),
            ("bind".to_owned(), vec!["C-c h".to_owned(), "hello".to_owned()]),
        ]
    );

    ruby.run_command("hello").expect("command runs");
    assert_eq!(
        *events.lock().expect("events lock"),
        vec![
            ("command".to_owned(), vec!["hello".to_owned()]),
            ("bind".to_owned(), vec!["C-c h".to_owned(), "hello".to_owned()]),
            ("insert".to_owned(), vec!["hello".to_owned()]),
        ]
    );
}

#[test]
fn mode_bind_forwards_mode_key_and_command_to_host() {
    let events = Arc::new(Mutex::new(Vec::new()));
    let mut ruby = Ruby::new(recording_host(Arc::clone(&events))).expect("Ruby initializes");

    ruby.eval("Editor.bind_in_mode('dired-mode', 'g', :refresh)", "init.rb")
        .expect("config evaluates");
    assert_eq!(
        *events.lock().expect("events lock"),
        vec![("bind_in_mode".to_owned(), vec!["dired-mode".to_owned(), "g".to_owned(), "refresh".to_owned()])]
    );
}

#[test]
fn command_registry_keeps_captures_alive_across_gc() {
    let events = Arc::new(Mutex::new(Vec::new()));
    let mut ruby = Ruby::new(recording_host(Arc::clone(&events))).expect("Ruby initializes");

    ruby.eval(
        "captured = ('captured-' + 'value')\nEditor.command(:retained) { Editor.insert(captured) }\n1000.times { 'garbage' * 100 }",
        "init.rb",
    )
    .expect("config evaluates");
    for _ in 0..3 {
        ruby.full_gc();
    }
    ruby.run_command("retained").expect("command survives GC");
    assert_eq!(
        *events.lock().expect("events lock"),
        vec![
            ("command".to_owned(), vec!["retained".to_owned()]),
            ("insert".to_owned(), vec!["captured-value".to_owned()]),
        ]
    );
}

#[test]
fn command_errors_and_missing_commands_do_not_break_vm() {
    let events = Arc::new(Mutex::new(Vec::new()));
    let mut ruby = Ruby::new(recording_host(Arc::clone(&events))).expect("Ruby initializes");

    let missing = ruby.run_command("missing").expect_err("missing command");
    assert!(missing.contains("Unknown command: missing"), "{missing}");
    ruby.eval("Editor.command(:broken) { raise 'broken command' }", "init.rb")
        .expect("config evaluates");
    assert!(ruby.run_command("broken").expect_err("command failure").contains("broken command"));
    assert_eq!(ruby.eval("6 * 7", "test.rb"), Ok("42".to_owned()));
}

#[test]
fn host_errors_become_ruby_runtime_errors() {
    let mut ruby = Ruby::new(Box::new(|_, _| Err("boom".to_owned()))).expect("Ruby initializes");
    assert_eq!(
        ruby.eval("begin; Editor.insert('x'); rescue => e; \"#{e.class}: #{e.message}\"; end", "test.rb"),
        Ok("\"RuntimeError: boom\"".to_owned())
    );
}
