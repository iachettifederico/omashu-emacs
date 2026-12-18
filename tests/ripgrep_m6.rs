use omashu_emacs::ripgrep::{build_arguments, split_input};

#[test]
fn consult_input_splits_async_pattern_options_and_local_filter() {
    assert_eq!(split_input("#needle"), Some(("needle".into(), Vec::new(), "".into())));
    assert_eq!(split_input("#needle#filter"), Some(("needle".into(), Vec::new(), "filter".into())));
    assert_eq!(split_input("#foo#"), Some(("foo".into(), Vec::new(), "".into())));
    assert_eq!(split_input("#word -C3 -- --hidden#local"), Some(("word -C3".into(), vec!["--hidden".into()], "local".into())));
}

#[test]
fn consult_patterns_use_recorded_pcre_and_case_rules() {
    assert_eq!(build_arguments("needle", &[]).unwrap(), vec!["-e", "needle"]);
    assert_eq!(build_arguments("alpha beta", &[]).unwrap(), vec!["-P", "-e", "^(?=.*alpha)(?=.*beta)"]);
    assert_eq!(build_arguments("Needle", &[]).unwrap(), vec!["-e", "Needle"]);
    assert_eq!(build_arguments(r"foo\|bar", &[]).unwrap(), vec!["-e", "foo|bar"]);
}
