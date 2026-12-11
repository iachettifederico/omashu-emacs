mod support;

use support::oracle;

/// Dired listing, navigation, file-operation, omit, and narrowing replay contract.
#[test]
fn replays_every_dired_recording() {
    let report = oracle::replay_dired().expect("dired fixtures load");
    assert!(report.skipped().is_empty(), "all Dired recordings must replay");
    assert_eq!(report.replayed_count(), 20, "all recordings replay");
    assert!(report.mismatches().is_empty(), "fixture mismatches:\n{}", report.mismatches().join("\n"));
}
