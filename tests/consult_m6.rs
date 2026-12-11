mod support;

use support::oracle;

#[test]
fn replays_consult_yank_pop_recordings() {
    let report = oracle::replay_group("consult").expect("consult fixtures load");
    assert_eq!(report.replayed_count(), 7, "all recorded Consult cases replay");
    assert!(report.skipped().is_empty(), "no Consult recordings are skipped: {report:#?}");
    assert!(report.divergences().is_empty(), "consult has no approved divergences: {report:#?}");
    assert!(report.mismatches().is_empty(), "fixture mismatches: {report:#?}");
}
