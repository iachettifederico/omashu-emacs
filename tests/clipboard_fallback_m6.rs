//! Own test binary: it supplies fake Wayland commands and never accesses the system clipboard.

use std::{fs, time::{Duration, Instant}};

#[cfg(unix)]
#[test]
fn wayland_fallback_drains_large_paste_and_times_out_nonreading_copy() {
    let directory = tempfile::tempdir().unwrap();
    let paste = directory.path().join("wl-paste");
    let copy = directory.path().join("wl-copy");
    fs::write(&paste, "#!/bin/sh\nyes x | head -c 70000\n").unwrap();
    fs::write(&copy, "#!/bin/sh\nsleep 2\n").unwrap();
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&paste, fs::Permissions::from_mode(0o755)).unwrap();
    fs::set_permissions(&copy, fs::Permissions::from_mode(0o755)).unwrap();
    let old_path = std::env::var_os("PATH").unwrap_or_default();
    let mut path = directory.path().as_os_str().to_os_string();
    path.push(":");
    path.push(&old_path);
    // SAFETY: this dedicated test binary has exactly one test.
    unsafe { std::env::set_var("PATH", path); }

    let pasted = omashu_emacs::clipboard::wayland_get_text().expect("large fake wl-paste is drained");
    assert!(pasted.len() > 65_536);
    let started = Instant::now();
    assert_eq!(omashu_emacs::clipboard::wayland_set_text(&"x".repeat(100_000)).unwrap_err(), "clipboard command timed out");
    assert!(started.elapsed() < Duration::from_secs(1), "copy timeout includes blocked stdin writer");
}
