//! Pure S5 parser and L8 evaluator coverage; no user configuration is read.
use omashu_emacs::{elisp_subset::{self, Context, Error, Value}, snippets};

fn context<'a>(yas_text: &'a str) -> Context<'a> {
    Context { file_name: Some("app/models/user_profile.rb"), buffer_name: "user_profile.rb", yas_text }
}

#[test]
fn parses_and_recomputes_all_yasnippet_shapes() {
    let template = snippets::parse("${1:parent ${2:child} \\} \\$ \\` \\\\}${1} ${1:$(downcase yas-text)} ${1/(.*)/[$1]/g} `stamp` $0 ${0:done}");
    let (text, _fields, mirrors, mut state) = snippets::instantiate(&template, |expression, _| Ok(if expression == "stamp" { "once".into() } else { expression.to_string() })).unwrap();
    assert_eq!(text, "parent child } $ ` \\parent child } $ ` \\ downcase yas-text [parent child } $ ` \\] once  done");
    let simple = snippets::parse("${1:parent ${2:child}}");
    let (_, simple_fields, _, _) = snippets::instantiate(&simple, |_, _| Ok(String::new())).unwrap();
    assert_eq!(simple_fields[0].number, 1);
    assert_eq!(simple_fields[0].start, 0);
    assert_eq!(mirrors.len(), 3);
    let update = snippets::recompute(&mut state, 1, "Hello".into(), |expression, yas_text| Ok(if expression.contains("downcase") { yas_text.to_lowercase() } else { expression.into() })).unwrap();
    assert_eq!(update.text, "HelloHello hello [Hello] once  done");
    assert!(update.fields[0].children.is_empty(), "editing a parent field removes nested children");
    let offset = snippets::parse("`stamp` ${1:value} ${1/(.*)/[$1]/} $0");
    let (expanded, mut offset_state) = snippets::instantiate_expansion(&offset, |expression, _| Ok(if expression == "stamp" { "prefix".into() } else { expression.into() })).unwrap();
    assert_eq!(expanded.exit_offset, Some(21));
    let rerendered = snippets::recompute(&mut offset_state, 1, "x".into(), |expression, _| Ok(if expression == "stamp" { "prefix".into() } else { expression.into() })).unwrap();
    assert_eq!(rerendered.text, "prefix x [x] ");
    assert_eq!(rerendered.exit_offset, Some(13));
}

#[test]
fn inventory_elisp_closed_set_and_errors() {
    let c = context("HELLO@");
    let expressions = [
        "yas/choose-value '(\"/usr/bin/env ruby\" \"/bin/bash\" \"/bin/sh\")",
        "if (> (length yas-text) 1) \"yes\" \"no\"", "replace-regexp-in-string \"\\@\" \"\" yas-text",
        "(let ((fn (capitalize (file-name-nondirectory (file-name-sans-extension (or (buffer-file-name) (buffer-name (current-buffer)))))))) (replace-regexp-in-string \"-\" \" - \" (replace-regexp-in-string \"\\[_*\\]\" \" \" fn)))",
        "yas/choose-value '(\"t\" \"nil\")", "yas/choose-value '(\"info\" \"overview\" \"content\" \"showall\" \"nil\")",
        "yas/choose-value '(\"<link rel='stylesheet' type='text/css' href='css/style.css' />\" \"<style></style>\" \"\")", "yas-choose-value '(\"overview\" \"content\" \"showall\" \"showeverything\")",
        "if (> (length text) 1) \"yes\" \"no\"", "(let ((fn (capitalize (file-name-nondirectory (file-name-sans-extension (or (buffer-file-name) (buffer-name (current-buffer)))))))) (replace-regexp-in-string \"\\[_*\\]\" \"\" fn))",
        "(file-name-nondirectory (file-name-sans-extension (or (buffer-file-name) (buffer-name (current-buffer)))))", "(let ((fn (capitalize (file-name-nondirectory (file-name-sans-extension (or (buffer-file-name) (buffer-name (current-buffer)))))))) (replace-regexp-in-string \"_\" \"\" fn))",
        "(downcase (file-name-nondirectory (file-name-sans-extension (buffer-file-name))))", "(let ((fn \"\")) (replace-regexp-in-string \"_spec.rb\\$\" \"\" fn))",
        "(jeg2/camelize (file-name-nondirectory (file-name-sans-extension (buffer-file-name))))", "(replace-regexp-in-string \"_spec.rb\\$\" \"\" (buffer-name (current-buffer)))",
        "(file-name-nondirectory (file-name-sans-extension (or (buffer-file-name) (buffer-name (current-buffer)))))",
    ];
    for expression in expressions.into_iter().filter(|expression| !expression.contains("jeg2/camelize")) { assert!(elisp_subset::evaluate_value(expression, &c).is_ok(), "{expression}"); }
    assert_eq!(elisp_subset::evaluate_value("(capitalize (file-name-nondirectory (file-name-sans-extension (buffer-file-name))))", &c), Ok(Value::Text("UserProfile".into())));
    assert_eq!(elisp_subset::evaluate_value("(yas-choose-value '(\"a\" \"b\"))", &c), Ok(Value::Choice(vec!["a".into(), "b".into()])));
    assert_eq!(elisp_subset::evaluate_value("(jeg2/camelize \"x\")", &c), Err(Error::VoidFunction("jeg2/camelize".into())));
    assert_eq!(elisp_subset::evaluate_value("(message \"x\")", &c), Err(Error::Unsupported("(message \"x\")".into())));
}
