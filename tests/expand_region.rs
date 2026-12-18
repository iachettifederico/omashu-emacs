mod support;

use std::time::{Duration, Instant};

use omashu_emacs::{buffer::Buffer, editor::Editor};
use support::oracle;

const EXPAND_BOUND: Duration = Duration::from_secs(2);

#[test]
fn expand_region_recordings_match_emacs() {
    let report = oracle::replay_group("expand-region").expect("expand-region fixtures load");
    assert!(
        report.skipped().is_empty(),
        "unexpected skipped recordings: {:?}",
        report.skipped()
    );
    let divergences = report.divergences().iter().map(|divergence| {
        assert_eq!(divergence.reason, "user L7: granular syntax-tree expansion");
        divergence.name.as_str()
    }).collect::<Vec<_>>();
    assert_eq!(divergences, [
        "ruby symbol call chain", "ruby double quoted string", "ruby single quoted string and comment",
        "ruby nested delimiters", "ruby do end block", "ruby def and class blocks",
        "json property string nested braces", "javascript call chain comment and braces",
        "javascript active external region", "ruby non-ASCII words and string", "ruby do block after call",
        "ruby if block", "ruby nested module blocks", "ruby brace block", "json nested non-ASCII value",
        "ruby string if does not open a block", "ruby modifier if does not open a block",
        "ruby dotted class call does not open a block",
    ], "only recorded Ruby and js-json cases diverge under S5");
    assert!(
        report.mismatches().is_empty(),
        "expand-region recordings diverged:\n{}",
        report.mismatches().join("\n")
    );
    assert_eq!(
        report.replayed_count(),
        28,
        "every recorded expand-region case replays"
    );
}

#[test]
fn twenty_expansions_in_a_megabyte_ruby_buffer_stay_bounded() {
    let temporary = tempfile::tempdir().expect("temporary directory");
    let path = temporary.path().join("large.rb");
    let line = "items.each do |x|\n  puts x\nend\n";
    std::fs::write(&path, line.repeat(1024 * 1024 / line.len() + 1)).expect("Ruby fixture");
    let mut buffer = Buffer::open(&path).expect("Ruby buffer");
    let middle = buffer.size() / 2;
    buffer.set_point(middle).expect("middle point");
    let mut editor = Editor::new(buffer).expect("editor");

    let start = Instant::now();
    for _ in 0..20 {
        editor
            .run_command_by_name("expand-region")
            .expect("expand region");
    }
    let elapsed = start.elapsed();
    eprintln!("expand-region perf 1 MiB Ruby, 20 expansions: {elapsed:?}");
    assert!(elapsed < EXPAND_BOUND, "20 expansions took {elapsed:?}");
}
