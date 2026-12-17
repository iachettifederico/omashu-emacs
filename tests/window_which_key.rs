#![cfg(target_os = "linux")]

mod support;

use std::{fs, thread, time::Duration};
use support::window_harness::Harness;

#[test]
#[ignore = "requires Wayland, GPU, and Hyprland workspace 2"]
fn actual_window_shows_which_key_after_c_x_is_idle() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("which-key.txt");
    let screenshot = directory.path().join("which-key.png");
    fs::write(&file, "").unwrap();
    let mut harness = Harness::launch(&file).unwrap();
    harness.press("C-x").unwrap();
    thread::sleep(Duration::from_millis(500));
    harness.wait_idle().unwrap();
    harness.screenshot(&screenshot).unwrap();
    let image = harness.screenshot_image(&screenshot).unwrap();
    // The echo line is the last row; a continuation row is drawn immediately
    // above it and therefore contains foreground pixels in an otherwise empty file.
    let state = harness.state().unwrap();
    let bottom = state.window_height.saturating_sub(state.cell_height as u32 + 2);
    assert!(harness.rectangle_has_non_background(&screenshot, 0, bottom.saturating_sub(state.cell_height as u32), image.width(), bottom, [0, 0, 0, 0xff]).unwrap());
}
