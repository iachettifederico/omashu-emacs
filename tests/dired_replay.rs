mod support;

use support::oracle;

/// T3 listing replay contract. Navigation and later operations remain explicit skips
/// until their owning tasks implement them.
#[test]
fn replays_every_t3_listing_recording() {
    let report = oracle::replay_dired().expect("dired fixtures load");
    let expected_skips = [
        "point and next previous movement: T4",
        "top and bottom remaps: T4",
        "return opens directory: T4",
        "return opens file: T4",
        "up goes parent: T4",
        "alternate file replaces dired buffer: T4",
        "refresh rereads created file: T4",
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
    assert_eq!(report.replayed_count(), 3, "all T3 listing recordings replay");
    assert!(report.mismatches().is_empty(), "fixture mismatches:\n{}", report.mismatches().join("\n"));
}
