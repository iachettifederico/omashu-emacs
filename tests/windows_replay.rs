mod support;

use support::oracle;

#[test]
fn replays_every_recorded_t3_window_case() {
    let report = oracle::replay_windows().expect("windows fixtures load");
    assert_eq!(report.replayed_count(), 6, "every S1/S5 recording is replayed");
    let allowed_skips = vec![
        "windmove in a two by two layout and at frame edges: T4".to_owned(),
        "balance windows equalizes uneven splits: T4".to_owned(),
        "winner undo and redo restore layouts: T4".to_owned(),
        "winner undo with no history reports a message: T4".to_owned(),
    ];
    assert_eq!(report.skipped(), allowed_skips, "only explicit T4 cases may be skipped");
    assert!(report.mismatches().is_empty(), "fixture mismatches:\n{}", report.mismatches().join("\n"));
}
