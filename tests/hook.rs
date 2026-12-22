//! Runs the real program the way Claude Code does.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

const AXON: &str = env!("CARGO_BIN_EXE_axon");

/// Runs `command` as if it were in a project's session, with a hook's input.
fn start(command: &mut Command, home: &Path) -> Child {
    let mut child = command
        .env("HOME", home)
        .env("AXON_PROJECT", "site")
        .stdin(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    // It may have stopped already, without reading this.
    let _ = input.write_all(br#"{"session_id": "abc"}"#);
    child
}

/// Whether it stops by itself within this many tenths of a second.
fn stops(child: &mut Child, tenths: u32) -> bool {
    for _ in 0..tenths {
        if child.try_wait().unwrap().is_some() {
            return true;
        }
        sleep(Duration::from_millis(100));
    }
    false
}

#[test]
fn waits_only_in_a_session_that_axon_started() {
    let home = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("hook-test");
    let _ = fs::remove_dir_all(&home);
    let waiter = home.join(".axon/site/records/state/abc.waiter");
    fs::create_dir_all(home.join(".axon/site")).unwrap();

    // A `claude` that a session runs has Axon's variables too, but waiting
    // would keep it from ever exiting.
    let mut other = start(Command::new(AXON).args(["hook", "wait"]), &home);
    let stopped = stops(&mut other, 50);
    let _ = other.kill();
    assert!(stopped, "it hangs outside a session");
    assert!(!waiter.exists(), "it acted as if it were a session");

    let script = r#""$1" hook wait; exit"#;
    let mut session = start(
        Command::new("sh").args(["-c", script, "sh", AXON, "--sdk-url"]),
        &home,
    );
    // Once it has made its file, it's past every reason to stop.
    for _ in 0..50 {
        if !waiter.exists() {
            sleep(Duration::from_millis(100));
        }
    }
    let stopped = stops(&mut session, 5);
    // The hook notices that its parent is gone, and stops too.
    let _ = session.kill();
    let _ = session.wait();
    assert!(!stopped, "it doesn't wait in a session");
    assert!(waiter.exists());
}
