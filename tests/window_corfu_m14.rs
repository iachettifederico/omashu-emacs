#![cfg(target_os = "linux")]

mod support;

use std::{fs, thread, time::Duration};
use support::window_harness::Harness;

#[test]
#[ignore = "requires Wayland, GPU, and Hyprland workspace 2"]
fn actual_window_shows_corfu_popup_after_auto_delay() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("corfu.txt");
    let screenshot = directory.path().join("corfu.png");
    fs::write(&file, "alpha alphabet alpine\n").unwrap();
    let mut harness = Harness::launch(&file).unwrap();
    harness.press("M->").unwrap();
    harness.type_text("alp").unwrap();
    thread::sleep(Duration::from_millis(100));
    harness.wait_idle().unwrap();
    harness.screenshot(&screenshot).unwrap();
    let state = harness.state().unwrap();
    // The candidate popup starts on the row below point and has a highlighted
    // selection rectangle, so this cell-wide band contains non-background pixels.
    let top = state.cursor.y + state.cell_height as u32;
    let bottom = (top + state.cell_height as u32).min(state.window_height);
    assert!(harness.rectangle_has_non_background(&screenshot, state.cursor.x.saturating_sub(2), top, state.window_width.saturating_sub(12), bottom, [0, 0, 0, 0xff]).unwrap(),
        "Corfu popup pixels appear below point after its 0.05 s timer");
}
