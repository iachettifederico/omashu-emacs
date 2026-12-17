#![cfg(target_os = "linux")]

mod support;

use std::fs;

use support::window_harness::Harness;

#[test]
#[ignore = "requires Wayland, GPU, and Hyprland workspace 2"]
fn actual_window_routes_dead_keys_and_c_x_8_through_the_keymap() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("dead-keys.txt");
    fs::write(&file, "").unwrap();
    let mut harness = Harness::launch(&file).unwrap();

    harness.press("<dead-acute> e").unwrap();
    harness.press("C-x 8 ' e").unwrap();
    harness.wait_idle().unwrap();
    assert_eq!(harness.state().unwrap().contents, "éé");
}
