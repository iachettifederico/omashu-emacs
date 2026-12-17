#![cfg(target_os = "linux")]

mod support;

use std::fs;

use serde_json::Value;
use support::window_harness::Harness;

fn theme_background(face: &str) -> [u8; 4] {
    let theme: Value = serde_json::from_str(include_str!("../fixtures/theme.json")).unwrap();
    let color = theme["faces"][face]["background"].as_str().unwrap();
    let hex = color.strip_prefix('#').unwrap();
    [
        u8::from_str_radix(&hex[0..2], 16).unwrap(),
        u8::from_str_radix(&hex[2..4], 16).unwrap(),
        u8::from_str_radix(&hex[4..6], 16).unwrap(),
        0xff,
    ]
}

#[test]
#[ignore = "requires Wayland, GPU, and Hyprland workspace 2"]
fn actual_window_accepts_keys_reports_state_splits_and_captures_cursor() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("window-harness.txt");
    fs::write(&file, "").unwrap();
    let screenshot = directory.path().join("window.png");

    let mut harness = Harness::launch(&file).unwrap();
    harness.type_text("abc").unwrap();
    harness.wait_idle().unwrap();
    let state = harness.state().unwrap();
    assert_eq!(state.contents, "abc");
    assert_eq!(state.point, 3);

    harness.press("C-x 3").unwrap();
    harness.wait_idle().unwrap();
    let state = harness.state().unwrap();
    assert_eq!(state.windows.len(), 2);
    assert!(state.windows.iter().all(|window| window.buffer == state.buffer));

    harness.screenshot(&screenshot).unwrap();
    let image = harness.screenshot_image(&screenshot).unwrap();
    assert_eq!((image.width(), image.height()), (state.window_width, state.window_height));
    assert_eq!(harness.pixel(&screenshot, state.cursor.x, state.cursor.y).unwrap(), theme_background("cursor"));
    assert_eq!(harness.pixel(&screenshot, 0, 0).unwrap(), theme_background("default"));
}

#[test]
#[ignore = "requires Wayland, GPU, and Hyprland workspace 2"]
fn actual_window_draws_a_frame_with_more_rectangles_than_the_initial_buffer() {
    // features.org once panicked "visible region has too many rectangles": a dense
    // frame needs more than the 4096-vertex initial rectangle buffer.
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("features.org");
    fs::write(&file, include_str!("../features.org")).unwrap();
    let mut harness = Harness::launch(&file).unwrap();
    harness.wait_idle().unwrap();
    harness.press("M->").unwrap();
    harness.wait_idle().unwrap();
    let state = harness.state().unwrap();
    assert_eq!(state.contents.len(), include_str!("../features.org").len());
}
