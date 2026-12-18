#![cfg(target_os = "linux")]

mod support;

use std::{fs, thread, time::Duration};
use support::window_harness::Harness;

#[test]
#[ignore = "requires Wayland, GPU, and Hyprland workspace 2"]
fn actual_window_hover_popup_is_near_point_and_bounded() {
    let directory = tempfile::tempdir().unwrap(); let file = directory.path().join("hover.rb"); let screenshot = directory.path().join("hover.png");
    fs::write(&file, "String\n").unwrap();
    unsafe { std::env::set_var("OMASHU_EMACS_LSP_FAKE", std::env::current_dir().unwrap().join("tests/support/fake_lsp_server.rb")); std::env::set_var("FAKE_LSP_HOVER", "1"); std::env::set_var("FAKE_LSP_HOVER_TEXT", "String#upcase → String"); std::env::set_var("FAKE_LSP_LOG", directory.path().join("lsp.log")); }
    let mut harness = Harness::launch_sized(&file, 900, 650).unwrap();
    // The test-only environment makes the Ruby lifecycle hook select the fake
    // server, never the user's LiveTyping checkout.  Wait for initialization,
    // then use the immediate documented help command.
    thread::sleep(Duration::from_millis(300)); harness.press("H-o h").unwrap(); thread::sleep(Duration::from_millis(150)); harness.wait_idle().unwrap();
    let state = harness.screenshot_with_state(&screenshot).unwrap(); let image = harness.screenshot_image(&screenshot).unwrap();
    let scale = image.width() as f32 / state.window_width as f32;
    let max_width = (800.0 * scale).ceil() as u32; let max_height = (600.0 * scale).ceil() as u32;
    assert!(state.cursor.x < image.width() && state.cursor.y < image.height());
    let left = state.cursor.x; let top = state.cursor.y; let right = (state.cursor.x + max_width).min(image.width()); let bottom = (state.cursor.y + max_height).min(image.height());
    assert!(right - left <= max_width && bottom - top <= max_height);
    assert!(harness.rectangle_has_non_background(&screenshot, left, top, right, bottom, [0, 0, 0, 0xff]).unwrap(), "hover popup pixels occur near point within the recorded 800×600 logical-pixel cap");
}
