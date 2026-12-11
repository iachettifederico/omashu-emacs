mod support;

use support::oracle;

/// Dired listing and T4 navigation replay contract. Only later operation and narrowing
/// cases remain explicit skips until their owning tasks implement them.
#[test]
fn replays_every_t4_dired_recording() {
    let report = oracle::replay_dired().expect("dired fixtures load");
    let expected_skips = [
        "mark unmark and unmark all: T5",
        "delete flagged confirmation and tree: T5",
        "delete at point prompt and result: T5",
        "create directory prompt and result: T5",
        "rename prompt and listing: T5",
        "copy prompt and result: T5",
        "rename existing name error: T5",
        "create existing directory error: T5",
        "dired narrow keeps filter: T6",
        "dired narrow quit restores listing: T6",
    ].map(str::to_owned);
    assert_eq!(report.skipped(), expected_skips, "only future-task cases may skip");
    assert_eq!(report.replayed_count(), 10, "all T3/T4 recordings replay");
    assert!(report.mismatches().is_empty(), "fixture mismatches:\n{}", report.mismatches().join("\n"));
}
