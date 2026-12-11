mod support;

use support::oracle;

/// Dired listing, navigation, and file-operation replay contract. Only T6 narrowing
/// cases remain explicit skips until their owning task implements them.
#[test]
fn replays_every_t5_dired_recording() {
    let report = oracle::replay_dired().expect("dired fixtures load");
    let expected_skips = [
        "dired narrow keeps filter: T6",
        "dired narrow quit restores listing: T6",
    ].map(str::to_owned);
    assert_eq!(report.skipped(), expected_skips, "only future-task cases may skip");
    assert_eq!(report.replayed_count(), 18, "all T3/T5 recordings replay");
    assert!(report.mismatches().is_empty(), "fixture mismatches:\n{}", report.mismatches().join("\n"));
}
