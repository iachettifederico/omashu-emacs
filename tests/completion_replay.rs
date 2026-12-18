use omashu_emacs::completion::Completion;
use serde_json::Value;
use std::fs;

fn matching_fixture() -> Value {
    serde_json::from_str(&fs::read_to_string("fixtures/ivy-matching.json").unwrap()).unwrap()
}

fn interaction_fixture() -> Value {
    serde_json::from_str(&fs::read_to_string("fixtures/ivy-interaction.json").unwrap()).unwrap()
}

fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item.as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn replays_all_ivy_regex_plus_matching_cases() {
    let fixture = matching_fixture();
    let candidates = strings(&fixture["candidates"]);
    let cases = fixture["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 16, "the recording must retain all matching cases");

    // M14 L4: matching follows the user's orderless style, so the same Ivy inputs are replayed
    // against real orderless's results (fixtures/orderless.json `ivy_inputs`), not Ivy's.
    let orderless: Value = serde_json::from_str(&fs::read_to_string("fixtures/orderless.json").unwrap()).unwrap();
    let oracle = orderless["ivy_inputs"].as_array().unwrap();
    assert_eq!(oracle.len(), cases.len(), "every Ivy input has an orderless result");
    for (case, expected) in cases.iter().zip(oracle) {
        let input = case["input"].as_str().unwrap();
        assert_eq!(expected["input"].as_str().unwrap(), input);
        let mut completion = Completion::new(candidates.clone());
        completion.set_input(input);
        assert_eq!(completion.matches(), strings(&expected["matches"]), "input {input:?}");
    }
}

#[test]
fn replays_ivy_read_interaction_cases() {
    let fixture = interaction_fixture();
    let candidates = strings(&matching_fixture()["candidates"]);
    let names = [
        "ivy-read default initial",
        "ivy-read default navigation and accept",
        "ivy-read default wrap boundaries",
        "ivy-read default tab unique",
        "ivy-read default tab several",
        "ivy-read default ret no matches",
        "ivy-read custom count format",
    ];
    let cases: Vec<_> = fixture
        .as_array()
        .unwrap()
        .iter()
        .filter(|case| names.contains(&case["name"].as_str().unwrap()))
        .collect();
    assert_eq!(cases.len(), names.len());

    for case in cases {
        let mut completion = Completion::new(candidates.clone());
        if case["name"] == "ivy-read custom count format" {
            completion.set_counter_format("(%d/%d) ");
        }

        let result = match case["name"].as_str().unwrap() {
            "ivy-read default initial" => None,
            "ivy-read default navigation and accept" => {
                completion.insert("fi");
                assert_snapshot(&completion, &case["snapshots"][0]);
                completion.next();
                assert_snapshot(&completion, &case["snapshots"][1]);
                completion.next();
                assert_snapshot(&completion, &case["snapshots"][2]);
                completion.previous();
                assert_snapshot(&completion, &case["snapshots"][3]);
                completion.accept()
            }
            "ivy-read default wrap boundaries" => {
                completion.previous();
                assert_snapshot(&completion, &case["snapshots"][0]);
                for _ in 0..10 {
                    completion.next();
                }
                assert_snapshot(&completion, &case["snapshots"][1]);
                None
            }
            "ivy-read default tab unique" => {
                completion.insert("describe-f");
                assert_snapshot(&completion, &case["snapshots"][0]);
                completion.tab();
                assert_snapshot(&completion, &case["snapshots"][1]);
                None
            }
            "ivy-read default tab several" => {
                completion.insert("fi");
                assert_snapshot(&completion, &case["snapshots"][0]);
                completion.tab();
                assert_snapshot(&completion, &case["snapshots"][1]);
                None
            }
            "ivy-read default ret no matches" => {
                completion.insert("zzz");
                assert_snapshot(&completion, &case["snapshots"][0]);
                completion.accept()
            }
            "ivy-read custom count format" => {
                assert_snapshot(&completion, &case["snapshots"][0]);
                None
            }
            name => panic!("unhandled recorded ivy-read case: {name}"),
        };

        if case["outcome"] == "returned" {
            assert_eq!(result.as_deref(), case["result"].as_str());
        }
    }
}

fn assert_snapshot(completion: &Completion, snapshot: &Value) {
    assert_eq!(
        completion.display_prompt("Pick: "),
        snapshot["display_prompt"].as_str().unwrap(),
        "snapshot {}",
        snapshot["label"].as_str().unwrap()
    );
    assert_eq!(
        completion.display_lines(snapshot["ivy_height"].as_u64().unwrap() as usize),
        strings(&snapshot["candidate_lines"])
    );
    assert_eq!(
        completion.selected_index(),
        snapshot["selected_index"].as_u64().unwrap() as usize
    );
}

#[test]
fn handles_empty_candidates_and_input_and_selection_boundaries() {
    let mut empty = Completion::new(Vec::<String>::new());
    assert_eq!(empty.input(), "");
    assert!(empty.matches().is_empty());
    assert_eq!(empty.selected_index(), 0);
    assert_eq!(empty.accept(), Some(String::new()));
    empty.tab();
    assert_eq!(empty.input(), "");

    let mut completion = Completion::new(vec!["alpha".into(), "beta".into()]);
    completion.previous();
    assert_eq!(completion.selected_index(), 0);
    completion.next();
    completion.next();
    assert_eq!(completion.selected_index(), 1);
    completion.set_input("zzz");
    assert_eq!(completion.selected_index(), 0);
    completion.tab();
    assert_eq!(completion.input(), "zzz");
}

#[test]
fn input_edits_refilter_and_reset_selection() {
    let mut completion = Completion::new(vec!["alpha".into(), "alpine".into()]);
    completion.next();
    completion.insert("alp");
    assert_eq!(completion.selected_index(), 0);
    completion.next();
    completion.delete();
    assert_eq!(completion.input(), "al");
    assert_eq!(completion.selected_index(), 0);
}

#[test]
fn supports_initial_selection_counter_formats_and_visible_windows() {
    let candidates = (0..12).map(|index| format!("candidate-{index}"));
    let mut completion = Completion::with_initial_selection(candidates.collect(), 1);
    assert_eq!(completion.selected_index(), 1);
    assert_eq!(completion.display_prompt("Pick: "), "12   Pick: ");
    let many = Completion::new((0..3261).map(|index| index.to_string()).collect());
    assert_eq!(many.display_prompt("M-x "), "3261 M-x ");
    let none = Completion::new(Vec::<String>::new());
    assert_eq!(none.display_prompt("Pick: "), "0    Pick: ");
    completion.set_counter_format("(%d/%d) ");
    assert_eq!(completion.display_prompt("Pick: "), "(2/12) Pick: ");
    for _ in 0..10 {
        completion.next();
    }
    assert_eq!(completion.selected_index(), 11);
    assert_eq!(completion.display_lines(10).last(), Some(&"candidate-11".to_owned()));
}
