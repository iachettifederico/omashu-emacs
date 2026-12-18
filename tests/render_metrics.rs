//! The cursor must sit exactly where the font draws the character at point.
//! User report (L13): "If I hit space several times, the cursor moves faster than the space".

use glyphon::FontSystem;
use omashu_emacs::{render::{glyph_x, glyph_x_with_face, measure_cell_width}, theme::Theme};

#[test]
fn cell_width_matches_the_shaped_advance_of_spaces() {
    let mut fonts = FontSystem::new();
    let cell = measure_cell_width(&mut fonts);
    assert!(cell > 0.0, "the editor font must have a positive advance");

    // The 'x' after N spaces is where the cursor goes after typing N spaces.
    for spaces in [1usize, 8, 40] {
        let line = format!("{}x", " ".repeat(spaces));
        let actual = glyph_x(&mut fonts, &line, spaces);
        let expected = spaces as f32 * cell;
        assert!(
            (actual - expected).abs() < 0.5,
            "after {spaces} spaces the glyph is at {actual}px but the cursor would be at {expected}px"
        );
    }
}

#[test]
fn cell_width_matches_letters_too() {
    let mut fonts = FontSystem::new();
    let cell = measure_cell_width(&mut fonts);
    let actual = glyph_x(&mut fonts, "abc def ghi", 8);
    assert!((actual - 8.0 * cell).abs() < 0.5, "glyph at {actual}px, cursor at {}px", 8.0 * cell);
}

#[test]
fn bold_and_italic_spans_preserve_cell_positions() {
    let mut fonts = FontSystem::new();
    let theme = Theme::load();
    let cell = measure_cell_width(&mut fonts);
    for face in ["font-lock-preprocessor-face", "font-lock-function-call-face"] {
        let actual = glyph_x_with_face(&mut fonts, "abc def ghi", 8, theme.face(face));
        assert!((actual - 8.0 * cell).abs() < 0.5, "{face}: glyph at {actual}px, expected {}px", 8.0 * cell);
    }
}
