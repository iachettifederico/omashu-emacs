use omashu_emacs::theme::Theme;

#[test]
fn ordinary_ruby_faces_keep_the_recorded_shared_theme_colors() {
    let theme = Theme::load();
    assert_eq!(theme.face("font-lock-string-face").foreground.hex(), "#a8ff60");
    assert_eq!(theme.face("font-lock-constant-face").foreground.hex(), "#99cc99");
    assert_eq!(theme.face("font-lock-builtin-face").foreground.hex(), "#ff73fd");
}
