#![cfg(target_os = "linux")]

mod support;

use std::fs;
use support::window_harness::Harness;

#[test]
#[ignore = "requires Wayland, GPU, and Hyprland workspace 2"]
fn show_paren_draws_the_recorded_underline_on_the_matching_opener() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("show-paren.txt");
    let screenshot = directory.path().join("show-paren.png");
    fs::write(&file, "").unwrap();
    let mut harness = Harness::launch(&file).unwrap();
    harness.type_text("(x)").unwrap();
    harness.wait_idle().unwrap();
    let state = harness.state().unwrap();
    harness.screenshot(&screenshot).unwrap();

    // Point is after the closer.  The opener is three cells to its left; sample
    // only its bottom two physical pixels, where show-paren-match's underline is drawn.
    let right = state.cursor.x.saturating_sub((2.0 * state.cell_width) as u32);
    let left = right.saturating_sub(state.cell_width as u32);
    let top = state.cursor.y + state.cell_height as u32 - 2;
    let bottom = state.cursor.y + state.cell_height as u32;
    assert!(harness.rectangle_has_non_background(&screenshot, left, top, right, bottom, [0, 0, 0, 0xff]).unwrap(),
        "show-paren underline is visible under the matching opener");
}
