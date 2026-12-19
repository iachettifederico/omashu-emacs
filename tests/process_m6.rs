use std::{process::Command, time::{Duration, Instant}};

use omashu_emacs::process::ProcessManager;

// Generous upper bound for conditions that normally hold within milliseconds. Tests wait for the
// condition itself; this deadline only bounds a real failure on a slow or heavily loaded builder.
const DEADLINE: Duration = Duration::from_secs(20);

fn drain_until(manager: &mut ProcessManager, predicate: impl Fn(&ProcessManager, &[String]) -> bool) -> Vec<String> {
    let deadline = Instant::now() + DEADLINE;
    let mut lines = Vec::new();
    while Instant::now() < deadline {
        manager.drain(|output| lines.push(output.line));
        if predicate(manager, &lines) { return lines; }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("process did not finish; received {lines:?}");
}

#[cfg(unix)]
#[test]
fn reads_more_than_a_pipe_buffer_before_reaping() {
    let mut manager = ProcessManager::new();
    let mut command = Command::new("sh");
    command.args(["-c", "i=0; while [ $i -lt 20000 ]; do printf 'line-%05d\\n' $i; i=$((i+1)); done"]);
    manager.spawn(&mut command, 1).expect("spawn writer");
    let lines = drain_until(&mut manager, |manager, _| manager.live_count() == 0);
    assert_eq!(lines.len(), 20_000);
    assert_eq!(manager.live_count(), 0, "finished child is reaped");
}

#[cfg(unix)]
#[test]
fn drain_returns_after_stdout_eof_without_waiting_for_child_exit() {
    let mut manager = ProcessManager::new();
    let mut command = Command::new("sh");
    // The child closes stdout and keeps running well past DEADLINE, so the EOF must be reported
    // while it is still alive. drain is non-blocking: poll it until the reader reports EOF.
    command.args(["-c", "exec 1>&-; exec sleep 60"]);
    let id = manager.spawn(&mut command, 1).expect("spawn child");
    let started = Instant::now();
    while !manager.drain(|_| {}) {
        assert!(started.elapsed() < DEADLINE, "reader reported stdout EOF");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(started.elapsed() < DEADLINE, "drain waited for child exit");
    assert!(manager.is_live(id), "stdout EOF was reported before the child exited");
    manager.kill_all();
    assert_eq!(manager.live_count(), 0, "kill_all reaps the running child");
}

#[cfg(unix)]
#[test]
fn kill_reaps_a_running_process() {
    let mut manager = ProcessManager::new();
    let mut command = Command::new("sh");
    command.args(["-c", "sleep 30"]);
    let id = manager.spawn(&mut command, 1).expect("spawn sleeper");
    assert_eq!(manager.live_count(), 1);
    manager.kill(id);
    assert_eq!(manager.live_count(), 0);
}

// Parent (navigation-m6 L7): dropping the process manager (the Editor owns one) kills and reaps
// running children: no orphan keeps running, no zombie remains.
#[test]
fn dropping_the_manager_kills_and_reaps_running_children() {
    use std::{process::Command, thread, time::Instant};
    let directory = tempfile::tempdir().unwrap();
    let pid_file = directory.path().join("pid");
    let mut manager = omashu_emacs::process::ProcessManager::new();
    let mut command = Command::new("sh");
    command.arg("-c").arg(format!("echo $$ > '{}'; exec sleep 30", pid_file.display()));
    manager.spawn(&mut command, 1).unwrap();
    let deadline = Instant::now() + DEADLINE;
    let pid = loop {
        if let Ok(text) = std::fs::read_to_string(&pid_file) && !text.trim().is_empty() { break text.trim().to_owned(); }
        assert!(Instant::now() < deadline, "child never started");
        thread::sleep(Duration::from_millis(10));
    };
    assert!(std::path::Path::new(&format!("/proc/{pid}")).exists(), "child runs before drop");
    drop(manager);
    let deadline = Instant::now() + DEADLINE;
    while std::path::Path::new(&format!("/proc/{pid}")).exists() {
        assert!(Instant::now() < deadline, "child {pid} still exists (running or zombie) after drop");
        thread::sleep(Duration::from_millis(10));
    }
}
