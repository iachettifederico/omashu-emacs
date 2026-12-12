mod support;

use support::oracle;

#[test]
fn replays_recorded_dired_and_window_mouse_targets() {
    let report = oracle::replay_mouse_targets().expect("mouse target fixtures load");
    assert_eq!(report.replayed_count(), 6);
    assert!(report.skipped().is_empty(), "no target recordings are skipped: {report:#?}");
    assert!(report.mismatches().is_empty(), "mouse target recordings diverged:\n{}", report.mismatches().join("\n"));
}

#[test]
fn replays_recorded_ivy_candidate_mouse_semantics() {
    let report = oracle::replay_mouse_candidates().expect("mouse candidate fixtures load");
    assert_eq!(report.replayed_count(), 8);
    assert!(report.skipped().is_empty(), "no candidate recordings are skipped: {report:#?}");
    assert!(report.mismatches().is_empty(), "mouse candidate recordings diverged:\n{}", report.mismatches().join("\n"));
}
