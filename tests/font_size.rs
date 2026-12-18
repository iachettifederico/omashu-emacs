use omashu_emacs::{buffer::Buffer, editor::Editor, keys::Key, render::{MAX_FONT_SIZE, MIN_FONT_SIZE}};

fn press(editor: &mut Editor, notation: &str) { editor.handle_key(notation.parse::<Key>().unwrap()); }

#[test]
fn hyper_brackets_adjust_the_default_frame_font_in_exact_half_point_steps() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    assert_eq!(editor.default_font_size_points(), 15.0);
    assert!((editor.default_font_size_pixels() - 20.0).abs() < f32::EPSILON);

    press(&mut editor, "H-[");
    assert_eq!(editor.default_font_size_points(), 15.5);
    assert!((editor.default_font_size_pixels() - (15.5 * 4.0 / 3.0)).abs() < f32::EPSILON);
    press(&mut editor, "H-]");
    assert_eq!(editor.default_font_size_points(), 15.0);
}

#[test]
fn font_size_is_bounded_and_repeated_steps_round_trip_without_drift() {
    let mut editor = Editor::new(Buffer::new()).unwrap();
    for _ in 0..40 { press(&mut editor, "H-["); }
    for _ in 0..40 { press(&mut editor, "H-]"); }
    assert_eq!(editor.default_font_size_points(), 15.0);

    for _ in 0..200 { press(&mut editor, "H-["); }
    assert!(editor.default_font_size_pixels() <= MAX_FONT_SIZE);
    for _ in 0..400 { press(&mut editor, "H-]"); }
    assert!(editor.default_font_size_pixels() >= MIN_FONT_SIZE);
}

#[test]
fn combined_default_and_wheel_scaling_stays_within_render_bounds() {
    use std::time::Duration;
    use omashu_emacs::{keys::Modifiers, mouse::{MousePosition, WheelDirection, WheelEvent}};

    let mut editor = Editor::new(Buffer::new()).unwrap();
    for _ in 0..200 { press(&mut editor, "H-["); }
    for _ in 0..100 { editor.handle_wheel(WheelEvent::new(WheelDirection::Up, MousePosition::cell(1, 1), Modifiers { ctrl: true, ..Modifiers::default() }, Duration::ZERO)); }
    assert!(editor.render_font_size_pixels() <= MAX_FONT_SIZE);
    for _ in 0..400 { press(&mut editor, "H-]"); }
    for _ in 0..200 { editor.handle_wheel(WheelEvent::new(WheelDirection::Down, MousePosition::cell(1, 1), Modifiers { ctrl: true, ..Modifiers::default() }, Duration::ZERO)); }
    assert!(editor.render_font_size_pixels() >= MIN_FONT_SIZE);
}

#[test]
fn default_font_size_composes_with_control_wheel_scaling() {
    use std::time::Duration;
    use omashu_emacs::{keys::Modifiers, mouse::{MousePosition, WheelDirection, WheelEvent}};

    let mut editor = Editor::new(Buffer::new()).unwrap();
    press(&mut editor, "H-[");
    editor.handle_wheel(WheelEvent::new(WheelDirection::Up, MousePosition::cell(1, 1), Modifiers { ctrl: true, ..Modifiers::default() }, Duration::ZERO));
    assert!((editor.render_font_size_pixels() - editor.default_font_size_pixels() * 1.2).abs() < f32::EPSILON);
}
