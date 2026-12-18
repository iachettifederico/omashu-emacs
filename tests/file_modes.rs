use std::path::Path;

use omashu_emacs::buffer::Buffer;
use serde::Deserialize;
use tempfile::tempdir;

#[derive(Debug, Deserialize)]
struct RecordedMode {
    file: String,
    mode: String,
}

fn recorded_modes() -> Vec<RecordedMode> {
    serde_json::from_str(include_str!("../fixtures/file-modes.json")).expect("file-mode fixture is valid JSON")
}

/// The recorder writes `nil` when Emacs has no auto-mode-alist entry; opening
/// such a file enters the editor's fundamental-mode, Emacs's same fallback.
fn editor_mode(recorded: &str) -> &str {
    match recorded {
        "nil" => "fundamental-mode",
        mode => mode,
    }
}

fn open(directory: &Path, name: &str) -> Buffer {
    let path = directory.join(name);
    std::fs::write(&path, "# mode probe\n").expect("write temporary file");
    Buffer::open(&path).expect("open temporary file")
}

#[test]
fn makefile_indent_uses_a_real_recipe_tab() {
    let directory = tempdir().expect("temporary directory");
    let mut buffer = open(directory.path(), "Makefile");

    buffer.indent_for_tab();

    assert_eq!(buffer.mode_name(), "makefile-gmake-mode");
    assert_eq!(buffer.contents(), "\t# mode probe\n");
}

#[test]
fn associated_modes_highlight_with_their_available_grammar_or_fallback() {
    let directory = tempdir().expect("temporary directory");
    let make = open(directory.path(), "Makefile");
    assert!(!make.highlights(0, 1).is_empty(), "Makefile Tree-sitter grammar must highlight a recipe");

    let docker_path = directory.path().join("Dockerfile");
    std::fs::write(&docker_path, "FROM alpine # base\nRUN echo \"ok\"\n").expect("write Dockerfile probe");
    let docker = Buffer::open(&docker_path).expect("open Dockerfile probe");
    let docker_captures = docker.highlights(0, 2).into_iter().map(|span| span.3).collect::<Vec<_>>();
    assert!(docker_captures.iter().any(|capture| capture == "comment"));
    assert!(docker_captures.iter().any(|capture| capture == "string"));

    let ledger_path = directory.path().join("entry.journal");
    std::fs::write(&ledger_path, "2026-01-01 * \"Payee\" ; note\n").expect("write ledger probe");
    let ledger = Buffer::open(&ledger_path).expect("open ledger probe");
    let ledger_captures = ledger.highlights(0, 1).into_iter().map(|span| span.3).collect::<Vec<_>>();
    assert!(ledger_captures.iter().any(|capture| capture == "comment"));
    assert!(ledger_captures.iter().any(|capture| capture == "string"));
}

#[test]
fn file_associations_replay_the_recorded_emacs_modes() {
    let directory = tempdir().expect("temporary directory");
    let mismatches = recorded_modes().into_iter().filter_map(|case| {
        let actual = open(directory.path(), &case.file).mode_name().to_owned();
        let expected = editor_mode(&case.mode);
        (actual != expected).then(|| format!("{}: expected {expected}, got {actual}", case.file))
    }).collect::<Vec<_>>();

    assert!(mismatches.is_empty(), "file-mode associations diverged:\n{}", mismatches.join("\n"));
}
