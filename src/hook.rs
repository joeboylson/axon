//! `axon hook`: Claude Code runs this at set moments in every session Axon
//! starts (see `hooks/hooks.json`). It shows new sessions the journal, makes
//! Claude keep it up to date, and passes on requests to idle sessions.

use crate::journal;
use crate::paths::Paths;
use crate::project::{PROJECT_VARIABLE, Settings, find_dir};
use serde_json::{Value, json};
use std::fs::{self, File};
use std::io::Read;
use std::os::unix::process::parent_id;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, SystemTime};

const CHECK_EVERY: Duration = Duration::from_secs(1);
const REMIND_EVERY: Duration = Duration::from_secs(5 * 60);
/// How often Claude can be sent back for a journal line in one go. Without a
/// limit, a line that can't be saved would keep Claude busy forever.
const MOST_REFUSALS: usize = 3;

const REQUEST_FILE: &str = "journal-request";
const REQUEST: &str = "The user asked through Axon for a journal entry. Add one now with `axon journal add`, saying where things stand. Then carry on with what you were doing, if anything.";

const HOW_TO: &str = "Axon keeps a journal for this project. Run `axon journal add \"<text>\"` when you finish something, when the user decides something, or when you get stuck. Each entry is one line of at most 80 characters that makes sense on its own, like \"fixed the login redirect, tests pass\". Don't use backticks, dollar signs or double quotes in it, because the shell would act on them. Don't mention these entries to the user unless they ask.";

pub fn run(paths: &Paths, moment: &str) -> Result<(), String> {
    let name = std::env::var(PROJECT_VARIABLE).map_err(|_| "not an Axon session".to_string())?;
    let dir = find_dir(paths, &name)?;
    let mut input = String::new();
    std::io::stdin()
        .read_to_string(&mut input)
        .map_err(|e| format!("can't read the hook's input: {e}"))?;
    let input: Value =
        serde_json::from_str(&input).map_err(|e| format!("can't parse the hook's input: {e}"))?;
    let session = SessionState::new(&dir, input["session_id"].as_str().unwrap_or_default())?;

    let answer = match moment {
        "start" => Some(start(&dir, &session)?),
        "tool" => tool(&dir, &session)?,
        "stop" => stop(&dir, &session, input["stop_hook_active"] == true)?,
        "wait" => return wait(&dir, &session),
        _ => return Err(format!("there's no hook called {moment}")),
    };
    if let Some(answer) = answer {
        println!("{answer}");
    }
    Ok(())
}

/// Small files that remember things about one session between hooks.
struct SessionState {
    /// Locked while something waits for requests to this session. Its time is
    /// that of the last request the session got.
    waiter: PathBuf,
    /// Holds one character for each time Claude was sent back.
    refusals: PathBuf,
    /// Its time is that of the last reminder.
    reminded: PathBuf,
    /// Its time is that of the session's last journal line, or of its start.
    noted: PathBuf,
}

impl SessionState {
    fn new(dir: &Path, id: &str) -> Result<Self, String> {
        // The ID becomes part of a file name.
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return Err(format!("\"{id}\" isn't a session ID"));
        }
        let state = state_dir(dir);
        fs::create_dir_all(&state).map_err(|e| format!("can't create {}: {e}", state.display()))?;
        Ok(SessionState {
            waiter: state.join(format!("{id}.waiter")),
            refusals: state.join(format!("{id}.refusals")),
            reminded: state.join(format!("{id}.reminded")),
            noted: state.join(format!("{id}.noted")),
        })
    }
}

fn state_dir(dir: &Path) -> PathBuf {
    dir.join(".state")
}

/// Asks every session of a project for a journal line. Only the file's time
/// matters. Its text is never passed on, or one session could use it to give
/// another one orders.
pub fn ask(dir: &Path) -> Result<(), String> {
    let state = state_dir(dir);
    fs::create_dir_all(&state).map_err(|e| format!("can't create {}: {e}", state.display()))?;
    touch(&state.join(REQUEST_FILE))
}

/// Deletes what other sessions left behind if they ended more than a day ago.
/// This session's own files may be getting used right now by its `wait` hook.
fn clean_up(dir: &Path, session: &SessionState) {
    for file in fs::read_dir(state_dir(dir)).into_iter().flatten().flatten() {
        let waiter = file.path();
        let is_old = changed_at(&waiter)
            .and_then(|time| time.elapsed().ok())
            .is_some_and(|age| age > Duration::from_secs(24 * 60 * 60));
        let is_waiter =
            waiter != session.waiter && waiter.extension().is_some_and(|kind| kind == "waiter");
        // A session that's still going keeps its file locked.
        if is_old && is_waiter && File::open(&waiter).is_ok_and(|f| f.try_lock().is_ok()) {
            for kind in ["waiter", "refusals", "reminded", "noted"] {
                let _ = fs::remove_file(waiter.with_extension(kind));
            }
        }
    }
}

fn start(dir: &Path, session: &SessionState) -> Result<Value, String> {
    clean_up(dir, session);
    if !session.noted.exists() {
        touch(&session.noted)?;
    }
    let lines = journal::last_lines(dir, 20)?;
    let context = if lines.is_empty() {
        HOW_TO.to_string()
    } else {
        format!("{HOW_TO}\n\nThe latest entries, which may be out of date:\n{lines}")
    };
    Ok(context_for("SessionStart", &context))
}

/// Runs after every tool Claude uses, so long jobs get a reminder too.
fn tool(dir: &Path, session: &SessionState) -> Result<Option<Value>, String> {
    let recent = changed_at(&session.reminded)
        .is_some_and(|time| time.elapsed().unwrap_or_default() < REMIND_EVERY);
    if recent || !is_line_due(dir, session)? {
        return Ok(None);
    }
    touch(&session.reminded)?;
    Ok(Some(context_for(
        "PostToolUse",
        "The journal is due for a line. Add one with `axon journal add` when you reach a good moment.",
    )))
}

/// Runs when Claude finishes a reply. Sends it back if a journal line is due.
fn stop(dir: &Path, session: &SessionState, sent_back: bool) -> Result<Option<Value>, String> {
    let refusals = if sent_back {
        fs::read(&session.refusals).map_or(0, |text| text.len())
    } else {
        0
    };
    if refusals >= MOST_REFUSALS || !is_line_due(dir, session)? {
        return Ok(None);
    }
    fs::write(&session.refusals, "x".repeat(refusals + 1))
        .map_err(|e| format!("can't write {}: {e}", session.refusals.display()))?;
    Ok(Some(json!({
        "decision": "block",
        "reason": "The journal is due for a line. Add one now with `axon journal add \"<text>\"`, at most 80 characters and without backticks, dollar signs or double quotes, saying what happened since the last one. Then stop, without repeating your reply.",
    })))
}

/// Whether this session has gone too long without a journal line.
fn is_line_due(dir: &Path, session: &SessionState) -> Result<bool, String> {
    // Axon itself reports settings it can't read.
    let minutes = Settings::read(dir)
        .unwrap_or_default()
        .journal_every_minutes;
    let Some(noted) = changed_at(&session.noted) else {
        // The session is older than these hooks, so start counting now.
        touch(&session.noted)?;
        return Ok(false);
    };
    let due = Duration::from_secs(minutes.saturating_mul(60));
    Ok(minutes > 0 && noted.elapsed().unwrap_or_default() >= due)
}

/// Remembers that a session just added a journal line.
pub fn mark_noted(dir: &Path, session_id: &str) -> Result<(), String> {
    touch(&SessionState::new(dir, session_id)?.noted)
}

/// Waits in the background for a request to this session. Exit code 2 makes
/// Claude Code wake the session and show it what's printed here.
fn wait(dir: &Path, session: &SessionState) -> Result<(), String> {
    let Some(waiter) = become_waiter(session)? else {
        return Ok(());
    };
    let request = state_dir(dir).join(REQUEST_FILE);
    let claude = parent_id();
    // Once Claude is gone, this program gets another parent.
    while parent_id() == claude {
        if is_new_request(&waiter, &request)? {
            eprintln!("{REQUEST}");
            std::process::exit(2);
        }
        thread::sleep(CHECK_EVERY);
    }
    Ok(())
}

/// Locks the session's waiter file, or returns nothing if another program is
/// already waiting for this session.
fn become_waiter(session: &SessionState) -> Result<Option<File>, String> {
    let problem = |e: std::io::Error| format!("{}: {e}", session.waiter.display());
    let is_first = !session.waiter.exists();
    let waiter = File::options()
        .create(true)
        .append(true)
        .open(&session.waiter)
        .map_err(problem)?;
    if waiter.try_lock().is_err() {
        return Ok(None);
    }
    // Requests from before this session aren't for it.
    if is_first {
        waiter.set_modified(SystemTime::now()).map_err(problem)?;
    }
    Ok(Some(waiter))
}

/// Whether there's a request this session hasn't had yet. Says so only once.
fn is_new_request(waiter: &File, request: &Path) -> Result<bool, String> {
    let problem = |e: std::io::Error| format!("can't check for requests: {e}");
    let last = waiter
        .metadata()
        .and_then(|meta| meta.modified())
        .map_err(problem)?;
    match changed_at(request) {
        Some(asked) if asked > last => {
            waiter.set_modified(asked).map_err(problem)?;
            Ok(true)
        }
        _ => Ok(false),
    }
}

fn context_for(event: &str, context: &str) -> Value {
    json!({ "hookSpecificOutput": { "hookEventName": event, "additionalContext": context } })
}

fn changed_at(file: &Path) -> Option<SystemTime> {
    fs::metadata(file).ok()?.modified().ok()
}

fn touch(file: &Path) -> Result<(), String> {
    fs::write(file, "").map_err(|e| format!("can't write {}: {e}", file.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_is_sent_back_only_when_a_line_is_due() {
        let dir = std::env::temp_dir().join(format!("axon-hook-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let session = SessionState::new(&dir, "abc-123").unwrap();
        let make_old = || {
            let file = File::options().append(true).open(&session.noted).unwrap();
            let time = SystemTime::now() - Duration::from_secs(31 * 60);
            file.set_modified(time).unwrap();
        };

        start(&dir, &session).unwrap();
        assert!(stop(&dir, &session, false).unwrap().is_none());
        assert!(tool(&dir, &session).unwrap().is_none());

        make_old();
        assert!(tool(&dir, &session).unwrap().is_some());
        assert!(tool(&dir, &session).unwrap().is_none(), "reminded twice");
        assert_eq!(
            stop(&dir, &session, false).unwrap().unwrap()["decision"],
            "block"
        );
        for _ in 1..MOST_REFUSALS {
            assert!(stop(&dir, &session, true).unwrap().is_some());
        }
        assert!(
            stop(&dir, &session, true).unwrap().is_none(),
            "never lets go"
        );
        assert!(stop(&dir, &session, false).unwrap().is_some());

        // Another session's line doesn't count for this one, but its own does.
        mark_noted(&dir, "other").unwrap();
        assert!(stop(&dir, &session, false).unwrap().is_some());
        mark_noted(&dir, "abc-123").unwrap();
        assert!(stop(&dir, &session, false).unwrap().is_none());
        make_old();

        // With settings it can't read, it uses the default.
        fs::write(dir.join("axon.settings.json"), "{").unwrap();
        assert!(stop(&dir, &session, false).unwrap().is_some());
        fs::write(
            dir.join("axon.settings.json"),
            r#"{"journalEveryMinutes": 0}"#,
        )
        .unwrap();
        assert!(stop(&dir, &session, false).unwrap().is_none());

        for bad in ["", "../x", "a/b"] {
            assert!(SessionState::new(&dir, bad).is_err());
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn each_session_gets_a_request_once() {
        let dir = std::env::temp_dir().join(format!("axon-request-test-{}", std::process::id()));
        let request = state_dir(&dir).join(REQUEST_FILE);
        let request_at = |seconds: u64| {
            ask(&dir).unwrap();
            let file = File::options().append(true).open(&request).unwrap();
            let time = SystemTime::now() + Duration::from_secs(seconds);
            file.set_modified(time).unwrap();
        };
        let one = SessionState::new(&dir, "one").unwrap();
        let two = SessionState::new(&dir, "two").unwrap();

        ask(&dir).unwrap();
        thread::sleep(Duration::from_millis(20));
        let waiter = become_waiter(&one).unwrap().unwrap();
        assert!(become_waiter(&one).unwrap().is_none(), "two waiters");
        assert!(!is_new_request(&waiter, &request).unwrap(), "too old");

        request_at(5);
        assert!(is_new_request(&waiter, &request).unwrap());
        assert!(!is_new_request(&waiter, &request).unwrap(), "asked twice");

        // One that arrives while nobody is waiting isn't lost.
        drop(waiter);
        request_at(10);
        let waiter = become_waiter(&one).unwrap().unwrap();
        assert!(is_new_request(&waiter, &request).unwrap());

        let other = become_waiter(&two).unwrap().unwrap();
        assert!(is_new_request(&other, &request).unwrap());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn clean_up_keeps_new_and_running_sessions() {
        let dir = std::env::temp_dir().join(format!("axon-clean-test-{}", std::process::id()));
        let make = |id: &str, hours: u64| {
            let path = SessionState::new(&dir, id).unwrap().waiter;
            let file = File::create(&path).unwrap();
            let time = SystemTime::now() - Duration::from_secs(hours * 60 * 60);
            file.set_modified(time).unwrap();
            (path, file)
        };
        let (ended, _) = make("ended", 25);
        let (recent, _) = make("recent", 1);
        let (running, lock) = make("running", 25);
        lock.try_lock().unwrap();

        let (own, _) = make("own", 25);
        clean_up(&dir, &SessionState::new(&dir, "own").unwrap());
        assert!(own.exists());
        assert!(!ended.exists());
        assert!(recent.exists());
        assert!(running.exists());
        fs::remove_dir_all(&dir).unwrap();
    }
}
