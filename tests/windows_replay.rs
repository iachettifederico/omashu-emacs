mod support;

use support::oracle;

#[test]
fn replays_every_recorded_window_case() {
    let report = oracle::replay_windows().expect("windows fixtures load");
    let recorded: Vec<serde_json::Value> =
        serde_json::from_str(&std::fs::read_to_string("fixtures/windows.json").unwrap()).unwrap();
    assert_eq!(report.replayed_count(), recorded.len(), "every window recording is replayed");
    assert!(report.skipped().is_empty(), "no window recordings may be skipped");
    assert!(report.mismatches().is_empty(), "fixture mismatches:\n{}", report.mismatches().join("\n"));
}
