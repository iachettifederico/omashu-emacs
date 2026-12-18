use std::time::{Duration, Instant};

use omashu_emacs::{buffer::Buffer, editor::Editor, keys::Key, which_key::{Binding, Popup}};

fn press(editor: &mut Editor, notation: &str) { editor.handle_key(notation.parse::<Key>().unwrap()); }

fn bindings_from_page(page: &str) -> Vec<Binding> {
    page.lines().flat_map(|line| {
        let separators = line.match_indices(" : ").map(|(index, _)| index).collect::<Vec<_>>();
        separators.iter().enumerate().map(|(entry, separator)| {
            let key_start = line[..*separator].rfind(char::is_whitespace).map_or(0, |index| index + 1);
            let description_start = separator + " : ".len();
            let description_end = separators.get(entry + 1)
                .map(|next| line[..*next].rfind(char::is_whitespace).map_or(0, |index| index + 1))
                .unwrap_or(line.len());
            Binding {
                key: line[key_start..*separator].to_owned(),
                description: line[description_start..description_end].trim_end().to_owned(),
            }
        }).collect::<Vec<_>>()
    }).collect()
}

#[test]
fn replays_every_recorded_80_column_page_and_header() {
    let oracle: serde_json::Value = serde_json::from_str(include_str!("../fixtures/which-key-pages.json")).unwrap();
    let c_x = oracle.as_array().unwrap().iter().find(|case| case["name"] == "C-x pages at 80 columns").unwrap();
    let snapshots = c_x["snapshots"].as_array().unwrap();
    let mut bindings = snapshots.iter().take(3).flat_map(|snapshot| bindings_from_page(snapshot["which_key"].as_str().unwrap())).collect::<Vec<_>>();
    bindings.extend((0..60).map(|index| Binding { key: format!("z{index:02}"), description: "unrecorded continuation".into() }));
    let popup = Popup::new("C-x".into(), bindings, 80, 6);
    for (page, snapshot) in [0, 1, 2, 1].into_iter().zip(snapshots) {
        assert_eq!(popup.pages[page], snapshot["which_key"].as_str().unwrap().lines().map(str::to_owned).collect::<Vec<_>>());
    }
    assert_eq!(popup.header(), snapshots[0]["header"].as_str().unwrap());

    let c_c = oracle.as_array().unwrap().iter().find(|case| case["name"] == "C-c page at 80 columns").unwrap();
    let snapshot = &c_c["snapshots"][0];
    let popup = Popup::new("C-c".into(), bindings_from_page(snapshot["which_key"].as_str().unwrap()), 80, 6);
    assert_eq!(popup.pages[0], snapshot["which_key"].as_str().unwrap().lines().map(str::to_owned).collect::<Vec<_>>());
    assert_eq!(popup.header(), snapshot["header"].as_str().unwrap());
}

#[test]
fn replays_which_key_recording_after_the_recorded_idle_delay_and_pages() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.set_frame_size(80, 24);
    press(&mut editor, "C-x");
    let before = Instant::now();
    assert!(!editor.tick(before + Duration::from_millis(399)));
    assert!(editor.which_key_rows().is_empty());
    assert!(editor.tick(before + Duration::from_millis(401)));
    assert!(editor.which_key_rows().iter().all(|row| row.contains(" : ")));
    assert!(editor.echo_message().contains("[C-h paging/help]"));

    press(&mut editor, "C-h");
    press(&mut editor, "n");
    assert!(editor.echo_message().contains("(2 of"));
    press(&mut editor, "C-h");
    press(&mut editor, "p");
    assert!(editor.echo_message().contains("(1 of"));
    press(&mut editor, "C-g");
    assert!(editor.which_key_rows().is_empty(), "C-g closes popup");
}

#[test]
fn which_key_shows_deeper_only_continuations_as_prefixes() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.bind_global("H-o n a", "deep-command").unwrap();
    press(&mut editor, "H-o");
    assert!(editor.tick(Instant::now() + Duration::from_secs(1)));
    assert!(editor.which_key_rows().iter().any(|row| row.contains("n : +prefix")));
}

#[test]
fn ruby_prefix_uses_command_names_and_truncates_long_descriptions() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    editor.bind_global("H-o n", "ruby-path-to-constant").unwrap();
    editor.bind_global("H-o p", "ruby-command-".repeat(8)).unwrap();
    press(&mut editor, "H-o");
    assert!(editor.tick(Instant::now() + Duration::from_secs(1)));
    let rows = editor.which_key_rows().join("\n");
    assert!(rows.contains("n : ruby-path-to-constant"));
    assert!(rows.contains('…'));
}
