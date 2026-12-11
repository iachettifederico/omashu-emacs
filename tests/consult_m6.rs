mod support;

use support::oracle;

#[test]
fn replays_consult_yank_pop_recordings() {
    let report = oracle::replay_group("consult").expect("consult fixtures load");
    assert_eq!(report.replayed_count(), 2, "both recorded yank-pop cases replay");
    assert_eq!(report.skipped(), Vec::<String>::new());
    assert!(report.divergences().is_empty(), "consult has no approved divergences: {report:#?}");
    assert!(report.mismatches().is_empty(), "fixture mismatches: {report:#?}");
}
