mod support;

use std::fs;

use serde_json::Value;
use support::git_repo::MagitReplayRepo;

#[test]
fn recorded_status_builders_replay_their_setup_commands() {
    let recorded: Vec<Value> = serde_json::from_str(
        &fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/magit-status.json"))
            .expect("read Magit recording"),
    )
    .expect("parse Magit recording");

    assert_eq!(recorded.len(), 12, "all recorded S1 cases are retained");
    for case in recorded {
        let name = case["name"].as_str().expect("case name");
        let snapshot = case["snapshots"].as_array().expect("snapshots").first().expect("initial snapshot");
        let commands = snapshot["setup_commands"].as_array().expect("recorded setup commands");
        let repository = MagitReplayRepo::from_setup_commands(commands).unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(repository.git_output(&["log", "--format=%s"]), snapshot["git_log"].as_str().expect("recorded log"), "{name}");
        let head = repository.git_output(&["rev-parse", "--short", "HEAD"]);
        if let Some(status) = case["snapshots"].as_array().expect("snapshots").iter()
            .find_map(|snapshot| snapshot["contents"].as_str().filter(|contents| contents.contains("Unmerged into")))
        {
            assert!(status.contains(&head), "{name}: recorded status contains replayed HEAD hash");
        }
    }
}
