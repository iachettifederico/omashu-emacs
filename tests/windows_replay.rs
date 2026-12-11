mod support;

use support::oracle;

#[test]
fn replays_every_recorded_window_case() {
    let report = oracle::replay_windows().expect("windows fixtures load");
    assert_eq!(report.replayed_count(), 10, "every S1-S5 recording is replayed");
    assert!(report.skipped().is_empty(), "no window recordings may be skipped");
    assert!(report.mismatches().is_empty(), "fixture mismatches:\n{}", report.mismatches().join("\n"));
}
