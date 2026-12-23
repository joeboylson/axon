//! `axon open`, and the link to a project's session. `claude remote-control`
//! prints it, which ends up in the project's log.

use crate::list;
use crate::paths::Paths;
use crate::project::find_dir;
use crate::records;
use std::fs;
use std::io::IsTerminal;
use std::path::Path;
use std::process::{Command, Stdio};

/// The IDs in Claude's output since it last started, and whether each session is
/// still open. This isn't a documented format, so it may find nothing.
fn sessions(log: &str) -> Vec<(&str, bool)> {
    let latest = log.rfind("] Serving ").map_or("", |start| &log[start..]);
    let mut sessions: Vec<(&str, bool)> = Vec::new();
    for line in latest.lines() {
        let connected = line
            .contains("] Connected ")
            .then(|| line.split("/code/").nth(1)?.split('?').next())
            .flatten();
        let closed = line
            .split_once("] Session disconnected ")
            .and_then(|(_, rest)| rest.split_whitespace().last());
        let (id, is_open) = match (connected, closed) {
            (Some(id), _) => (id, true),
            (_, Some(id)) => (id, false),
            _ => continue,
        };
        if !is_session_id(id) {
            continue;
        }
        // One that reconnected is in there more than once.
        match sessions.iter_mut().find(|(known, _)| *known == id) {
            Some(session) => session.1 = is_open,
            None => sessions.push((id, is_open)),
        }
    }
    sessions
}

pub fn is_session_id(text: &str) -> bool {
    text.starts_with("session_") && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn read_log(dir: &Path) -> String {
    let bytes = fs::read(records::log(dir)).unwrap_or_default();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Every session Claude had open since it last started, closed or not.
pub fn all_ids(dir: &Path) -> Vec<String> {
    let log = read_log(dir);
    let ids = sessions(&log).into_iter().map(|(id, _)| id.to_string());
    ids.collect()
}

/// The link to the session that opened last and is still open.
pub fn current(dir: &Path) -> Option<String> {
    let log = read_log(dir);
    let open = sessions(&log).into_iter().rfind(|(_, is_open)| *is_open);
    open.map(|(id, _)| format!("https://claude.ai/code/{id}"))
}

/// Whether every session was closed, such as by archiving it in the app.
pub fn all_closed(dir: &Path) -> bool {
    let log = read_log(dir);
    let sessions = sessions(&log);
    !sessions.is_empty() && sessions.iter().all(|(_, is_open)| !is_open)
}

pub fn open(paths: &Paths, name: &str) -> Result<(), String> {
    // The manager has a session too.
    let dir = match name {
        crate::project::MANAGER => paths.manager_dir(),
        _ => find_dir(paths, name)?,
    };
    if !crate::process::is_served(&dir) {
        return Err(list::why_not_running(paths, name)?);
    }
    let link = current(&dir).ok_or_else(|| {
        format!("{name} has no open conversation right now. To get one: axon restart {name}")
    })?;
    println!("{link}");
    if can_open_a_browser() {
        let program = if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        // The link is there to click on if this doesn't work.
        let _ = Command::new(program)
            .arg(&link)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
    Ok(())
}

fn can_open_a_browser() -> bool {
    let is_set = |name| std::env::var_os(name).is_some();
    let has_screen = cfg!(target_os = "macos") || is_set("DISPLAY") || is_set("WAYLAND_DISPLAY");
    std::io::stdout().is_terminal() && has_screen && !is_set("SSH_CONNECTION")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir::TestDir;

    const LOG: &str = "\
[t] Serving /x · Spawn mode
[t] Connected · https://claude.ai/code/session_old?from=cli
[t] Serving /x · Spawn mode
[t] Connected · https://claude.ai/code/session_A1?from=cli
[t] Connected · https://claude.ai/code/session_B2?from=cli
[t] Session disconnected · session_B2
[t] Connected · https://claude.ai/code/odd;id?from=cli
";

    #[test]
    fn finds_the_open_session_since_the_last_start() {
        let dir = TestDir::new("link");
        fs::create_dir_all(records::dir(&dir)).unwrap();
        assert_eq!(current(&dir), None);
        assert!(!all_closed(&dir), "there's no telling without a log");

        fs::write(records::log(&dir), LOG).unwrap();
        assert_eq!(all_ids(&dir), ["session_A1", "session_B2"]);
        let link = "https://claude.ai/code/session_A1";
        assert_eq!(current(&dir).as_deref(), Some(link));

        let log = format!("{LOG}[t] Session disconnected · session_A1\n");
        fs::write(records::log(&dir), &log).unwrap();
        assert_eq!(current(&dir), None);
        assert!(all_closed(&dir));

        let log = format!("{log}[t] Connected · https://claude.ai/code/session_A1?from=cli\n");
        fs::write(records::log(&dir), log).unwrap();
        assert_eq!(current(&dir).as_deref(), Some(link), "it reconnected");
    }
}
