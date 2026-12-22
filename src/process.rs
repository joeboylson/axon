//! Looks at the programs running on this computer, which Linux lists in `/proc`.

use std::fs;
use std::os::unix::process::parent_id;
use std::path::{Path, PathBuf};

const PROCESSES: &str = "/proc";
/// Only sessions that `claude remote-control` starts itself have this. Another
/// `claude` that a session runs doesn't, though it inherits Axon's variables.
const SESSION_ARGUMENT: &str = "--sdk-url";

/// Whether a project's `claude remote-control` is running, whichever program
/// started it. It may still be offline.
pub fn is_served(dir: &Path) -> bool {
    !running_in(dir, "remote-control").is_empty()
}

/// The process IDs of the sessions that are open in a project.
pub fn sessions_in(dir: &Path) -> Vec<u32> {
    running_in(dir, SESSION_ARGUMENT)
}

/// Whether the program that started this one is an Axon session.
pub fn parent_is_session() -> bool {
    has_argument(parent_id(), SESSION_ARGUMENT)
}

/// The session that this program runs in, however deep.
pub fn own_session() -> Option<u32> {
    let mut id = parent_id();
    while id > 1 {
        if has_argument(id, SESSION_ARGUMENT) {
            return Some(id);
        }
        id = parent_of(id)?;
    }
    None
}

fn running_in(dir: &Path, argument: &str) -> Vec<u32> {
    let (Ok(dir), Ok(entries)) = (fs::canonicalize(dir), fs::read_dir(PROCESSES)) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| entry.file_name().to_str()?.parse().ok())
        .filter(|id| fs::read_link(folder(*id).join("cwd")).is_ok_and(|cwd| cwd == dir))
        .filter(|id| has_argument(*id, argument))
        .collect()
}

fn folder(id: u32) -> PathBuf {
    Path::new(PROCESSES).join(id.to_string())
}

fn has_argument(id: u32, argument: &str) -> bool {
    fs::read(folder(id).join("cmdline")).is_ok_and(|args| {
        args.split(|b| *b == 0)
            .any(|arg| arg == argument.as_bytes())
    })
}

fn parent_of(id: u32) -> Option<u32> {
    let status = fs::read_to_string(folder(id).join("status")).ok()?;
    let line = status.lines().find_map(|line| line.strip_prefix("PPid:"))?;
    line.trim().parse().ok()
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::test_dir::TestDir;
    use std::process::{Child, Command, Stdio};

    /// A stand-in for Claude with one argument. It runs until it's killed.
    pub fn start(dir: &Path, argument: &str) -> Child {
        Command::new("sh")
            .args(["-c", "read line", "sh", argument])
            .current_dir(dir)
            .stdin(Stdio::piped())
            .spawn()
            .unwrap()
    }

    pub fn stop(mut child: Child) {
        child.kill().unwrap();
        child.wait().unwrap();
    }

    #[test]
    fn finds_programs_by_folder_and_argument() {
        let home = TestDir::new("process");
        let (one, two) = (home.join("one"), home.join("two"));
        fs::create_dir_all(&one).unwrap();
        fs::create_dir_all(&two).unwrap();
        let server = start(&one, "remote-control");
        let session = start(&one, SESSION_ARGUMENT);
        let other = start(&two, "-p");

        assert!(is_served(&one) && !is_served(&two));
        assert_eq!(sessions_in(&one), [session.id()]);
        assert!(sessions_in(&two).is_empty());
        assert_eq!(parent_of(session.id()), Some(std::process::id()));

        for child in [server, session, other] {
            stop(child);
        }
        assert!(!is_served(&one) && sessions_in(&one).is_empty());
    }
}
