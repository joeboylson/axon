//! What Axon keeps about a project, all in its `records` folder. Claude can't
//! edit any of it directly.

use std::fs;
use std::path::{Path, PathBuf};

pub fn dir(project: &Path) -> PathBuf {
    project.join("records")
}

/// Everything the project's sessions print.
pub fn log(project: &Path) -> PathBuf {
    dir(project).join("axon.log")
}

pub fn journal(project: &Path) -> PathBuf {
    dir(project).join("journal.log")
}

/// One note per session and handoff.
pub fn handoffs(project: &Path) -> PathBuf {
    dir(project).join("handoffs")
}

/// Small files that Axon and its hooks use to keep track of sessions.
pub fn state(project: &Path) -> PathBuf {
    dir(project).join("state")
}

/// Says why the project's session doesn't start, while that's the case.
pub fn failure(project: &Path) -> PathBuf {
    state(project).join("failure")
}

/// There until the running Axon has restarted the project's session.
pub fn restart_request(project: &Path) -> PathBuf {
    state(project).join("restart-request")
}

/// Moves files from where versions before 0.12 kept them, and never replaces a
/// file that's already there. The journal and the hooks call this
/// first too, since sessions stay open for a moment after an update. Programs that have a
/// file open keep using it after it moves.
/// shortcut: delete this once nobody updates from before 0.12.
pub fn move_old(project: &Path) -> Result<(), String> {
    let moves = [
        (project.join("logs/axon.log"), log(project)),
        (project.join("journal.md"), journal(project)),
        (project.join(".state"), state(project)),
    ];
    for (old, new) in moves {
        if old.exists() && !new.exists() {
            fs::create_dir_all(dir(project))
                .and_then(|_| fs::rename(&old, &new))
                .map_err(|e| format!("can't move {}: {e}", old.display()))?;
        }
    }
    // Only goes if it's empty, so anything the user kept there stays.
    let _ = fs::remove_dir(project.join("logs"));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir::TestDir;

    #[test]
    fn move_old_keeps_everything_and_replaces_nothing() {
        let project = TestDir::new("records");
        let write = |path: PathBuf, text: &str| {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        write(project.join("logs/axon.log"), "log");
        write(project.join("journal.md"), "old journal");
        write(project.join(".state/a.noted"), "");
        move_old(&project).unwrap();
        assert_eq!(fs::read_to_string(log(&project)).unwrap(), "log");
        assert_eq!(
            fs::read_to_string(journal(&project)).unwrap(),
            "old journal"
        );
        assert!(state(&project).join("a.noted").exists());
        for old in ["logs", "journal.md", ".state"] {
            assert!(!project.join(old).exists(), "{old} is still there");
        }

        write(project.join("journal.md"), "another");
        write(project.join("logs/mine.txt"), "");
        move_old(&project).unwrap();
        assert_eq!(
            fs::read_to_string(journal(&project)).unwrap(),
            "old journal"
        );
        assert!(project.join("journal.md").exists());
        assert!(project.join("logs/mine.txt").exists());
    }
}
