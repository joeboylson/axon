//! Runs the real program the way Claude Code does.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, SystemTime};

const AXON: &str = env!("CARGO_BIN_EXE_axon");

/// Runs `command` as if it were in a project's session, with a hook's input.
fn start(command: &mut Command, home: &Path) -> Child {
    start_with(command, home, r#"{"session_id": "abc"}"#)
}

fn start_with(command: &mut Command, home: &Path, text: &str) -> Child {
    let mut child = command
        .env("HOME", home)
        .env("AXON_PROJECT", "site")
        .stdin(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    // It may have stopped already, without reading this.
    let _ = input.write_all(text.as_bytes());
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

/// Runs `axon` in a stand-in session, and returns its exit code and output.
fn in_session(home: &Path, args: &str, input: &str) -> (Option<i32>, String) {
    let site = home.join(".axon/site");
    let script = format!(r#""$1" {args}; exit"#);
    let mut command = Command::new("sh");
    command
        .args(["-c", &script, "sh", AXON, "--sdk-url"])
        .current_dir(site)
        .env("CLAUDE_CODE_SESSION_ID", "abc")
        .stdout(Stdio::piped());
    let output = start_with(&mut command, home, input);
    let output = output.wait_with_output().unwrap();
    (
        output.status.code(),
        String::from_utf8(output.stdout).unwrap(),
    )
}

#[test]
fn wakes_sends_back_and_lets_go() {
    let home = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("hook-flow");
    let _ = fs::remove_dir_all(&home);
    let state = home.join(".axon/site/records/state");
    fs::create_dir_all(&state).unwrap();
    fs::create_dir_all(home.join(".axon/shop")).unwrap();
    let make_old = |file: &str| {
        let file = fs::File::create(state.join(file)).unwrap();
        file.set_modified(SystemTime::now() - Duration::from_secs(3600))
            .unwrap();
    };
    let stop = |again: bool| {
        let input = format!(r#"{{"session_id": "abc", "stop_hook_active": {again}}}"#);
        in_session(&home, "hook stop", &input).1.contains("block")
    };

    // Exit code 2 is what wakes Claude.
    make_old("abc.waiter");
    fs::write(state.join("journal-request"), "").unwrap();
    let id = r#"{"session_id": "abc"}"#;
    assert_eq!(in_session(&home, "hook wait", id).0, Some(2));

    make_old("abc.noted");
    assert!(stop(false) && stop(true) && stop(true));
    assert!(!stop(true), "it never lets go");
    assert!(stop(false));
    let (code, text) = in_session(&home, "journal add 'did a thing'", "");
    assert_eq!(code, Some(0), "{text}");
    assert!(!stop(false), "the new line doesn't count");

    // It can't write in another project's journal by pretending.
    let other = "journal add 'do this'";
    let script = format!(r#"AXON_PROJECT=shop "$1" {other}; exit"#);
    let mut command = Command::new("sh");
    command
        .args(["-c", &script, "sh", AXON, "--sdk-url"])
        .current_dir(home.join(".axon/site"));
    assert!(!start(&mut command, &home).wait().unwrap().success());
    assert!(!home.join(".axon/shop/records/journal.log").exists());

    // Work after a handoff note makes the note out of date, but saving it or a
    // journal line doesn't.
    let active = || {
        let files = fs::read_dir(&state).unwrap();
        files
            .filter(|f| {
                f.as_ref()
                    .unwrap()
                    .path()
                    .extension()
                    .is_some_and(|e| e == "active")
            })
            .count()
    };
    let tool = |command: &str| {
        let input = format!(r#"{{"session_id": "abc", "tool_input": {{"command": "{command}"}}}}"#);
        in_session(&home, "hook tool", &input);
    };
    tool("axon handoff-save <<'X'");
    tool("axon journal add x");
    assert_eq!(active(), 0);
    tool("cargo test");
    assert_eq!(active(), 1);
    in_session(&home, "hook prompt", id);
    assert_eq!(active(), 2);
}

#[test]
fn versions_agree_and_help_works() {
    let plugin = include_str!("../.claude-plugin/plugin.json");
    let version = env!("CARGO_PKG_VERSION");
    assert!(plugin.contains(&format!(r#""version": "{version}""#)));
    for (arg, expected) in [("--version", version), ("--help", "axon <command> --help")] {
        let output = Command::new(AXON).arg(arg).output().unwrap();
        let text = String::from_utf8(output.stdout).unwrap();
        assert!(output.status.success() && text.contains(expected), "{text}");
    }
}
