use omashu_emacs::ruby::Ruby;

#[test]
fn nixpkgs_mruby_includes_fiber() {
    let mut ruby = Ruby::new(Box::new(|_, _| Ok(None))).expect("Ruby initializes");
    assert_eq!(ruby.eval("Fiber", "fiber-availability.rb"), Ok("Fiber".to_owned()));
}
