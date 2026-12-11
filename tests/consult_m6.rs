mod support;

use support::oracle;

#[test]
fn replays_consult_yank_pop_recordings() {
    let report = oracle::replay_group("consult").expect("consult fixtures load");
    assert_eq!(report.replayed_count(), 5, "all recorded yank-pop, project-find-file, and consult-line cases replay");
    assert_eq!(report.skipped(), [
        "consult-ripgrep project root: S4 async ripgrep is outside T4/T6",
        "consult-ripgrep current directory: S4 async ripgrep is outside T4/T6",
    ]);
    assert!(report.divergences().is_empty(), "consult has no approved divergences: {report:#?}");
    assert!(report.mismatches().is_empty(), "fixture mismatches: {report:#?}");
}
