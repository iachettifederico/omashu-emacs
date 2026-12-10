mod support;

use support::oracle;

#[test]
fn reports_a_deliberately_wrong_in_memory_expectation() {
    let report = oracle::replay_group_with("kill-ring", |case, expectation| {
        if case.name == "kill region" { expectation.with_after("wrong") } else { expectation }
    }).expect("kill-ring fixture loads");

    assert!(report.mismatches().iter().any(|mismatch| mismatch.contains("kill region") && mismatch.contains("after")),
        "the deliberately wrong expectation must be reported: {report:#?}");
}
