mod support;

use std::{fs, path::Path};

use omashu_emacs::theme::{Rgb, Theme};
use support::window_harness::Harness;

fn blend(foreground: Rgb, background: Rgb, opacity: f32) -> [u8; 4] {
    let channel = |foreground: u8, background: u8| (background as f32 + (foreground as f32 - background as f32) * opacity).round() as u8;
    [channel(foreground.0, background.0), channel(foreground.1, background.1), channel(foreground.2, background.2), 0xff]
}

fn near(actual: [u8; 4], expected: [u8; 4]) -> bool {
    actual.into_iter().zip(expected).all(|(actual, expected)| actual.abs_diff(expected) <= 1)
}

#[test]
#[ignore = "requires Wayland, GPU, and Hyprland workspace 2"]
fn actual_window_draws_dim_and_current_indent_guides() {
    let directory = tempfile::tempdir().unwrap();
    let ruby = directory.path().join("indent-bars.rb");
    fs::write(&ruby, "class A\n  def one\n\n    puts :value\n  end\nend\n").unwrap();
    let screenshot = directory.path().join("indent-bars.png");
    let mut harness = Harness::launch(&ruby).unwrap();
    // Point is initially on the class opener.  Move to the nested body so its
    // guide receives the brighter current-block color.
    harness.press("C-n C-n C-n").unwrap();
    harness.wait_idle().unwrap();
    harness.screenshot(Path::new(&screenshot)).unwrap();

    let state = harness.state().unwrap();
    let theme = Theme::load();
    let foreground = theme.face("line-number").foreground;
    let background = theme.face("default").background.unwrap();
    // Four line-number gutter cells, then indentation columns 2 and 4.
    let x = |column: f32| (12.0 + column * state.cell_width).round() as u32;
    let normal = harness.pixel(&screenshot, x(6.0), state.cursor.y).unwrap();
    let current = harness.pixel(&screenshot, x(8.0), state.cursor.y).unwrap();
    assert!(near(normal, blend(foreground, background, 0.35)), "normal guide pixel was {normal:?}");
    assert!(near(current, blend(foreground, background, 0.70)), "current guide pixel was {current:?}");
    assert!(current[0] > normal[0] && current[1] > normal[1] && current[2] > normal[2], "current guide must be brighter: {normal:?} vs {current:?}");
}
