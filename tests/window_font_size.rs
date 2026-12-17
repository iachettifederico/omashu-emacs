#![cfg(target_os = "linux")]

mod support;

use std::fs;
use support::window_harness::Harness;

#[test]
#[ignore = "requires Wayland, GPU, and Hyprland workspace 2"]
fn hyper_bracket_font_size_change_remeasures_the_real_window_cell_width() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("font-size.txt");
    fs::write(&file, "mm").unwrap();
    let mut harness = Harness::launch(&file).unwrap();
    harness.wait_idle().unwrap();
    let before = harness.state().unwrap().cell_width;
    harness.press("H-[").unwrap();
    harness.wait_idle().unwrap();
    let after = harness.state().unwrap().cell_width;
    assert!(after > before, "H-[ changes the frame-wide default font and its cell width: {before} -> {after}");
}
