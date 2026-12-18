use omashu_emacs::completion::{Completion, CompletionStyle, MatchRange};
use serde_json::Value;
use std::fs;

fn fixture() -> Value {
    serde_json::from_str(&fs::read_to_string("fixtures/orderless.json").unwrap()).unwrap()
}

fn strings(value: &Value) -> Vec<String> {
    value.as_array().unwrap().iter().map(|item| item.as_str().unwrap().to_owned()).collect()
}

fn ranges(value: &Value) -> Vec<MatchRange> {
    value.as_array().unwrap().iter().map(|range| MatchRange {
        start: range["start"].as_u64().unwrap() as usize,
        end: range["end"].as_u64().unwrap() as usize,
        face: range["face"].as_str().unwrap().to_owned(),
    }).collect()
}

#[test]
fn replays_orderless_filtering_dispatch_and_highlights() {
    let fixture = fixture();
    let cases = fixture["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 11, "the recorded Orderless corpus must remain complete");

    for case in cases {
        let candidates = strings(&case["orderless_filter"]);
        let all_candidates = if case["input"] == "" {
            candidates.clone()
        } else {
            strings(&cases[0]["orderless_filter"])
        };
        let mut completion = Completion::new(all_candidates);
        completion.set_input(case["input"].as_str().unwrap());
        assert_eq!(completion.matches(), candidates, "input {:?}", case["input"]);

        let expected_highlights: Vec<_> = case["completion_all_completions"].as_array().unwrap().iter().map(|entry| {
            (entry["candidate"].as_str().unwrap().to_owned(), ranges(&entry["ranges"]))
        }).collect();
        assert_eq!(completion.match_highlights(), expected_highlights, "input {:?}", case["input"]);
    }
}

#[test]
fn replays_partial_completion_for_file_candidates() {
    let fixture = fixture();
    let file = &fixture["file"];
    let mut completion = Completion::with_style(strings(&file["candidates"]), CompletionStyle::File);
    completion.set_input(file["input"].as_str().unwrap());

    assert_eq!(completion.matches(), strings(&file["completion_all_completions"]));
    let expected = file["matches"].as_array().unwrap().iter().map(|entry| {
        (entry["candidate"].as_str().unwrap().to_owned(), ranges(&entry["ranges"]))
    }).collect::<Vec<_>>();
    assert_eq!(completion.match_highlights(), expected, "replays ~/c/m-e partial-completion components and faces exactly");
}
