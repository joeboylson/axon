//! `axon`: keeps the sessions matched to `~/.axon`, and restarts any that stop.

use crate::handoff::{self, Progress};
use crate::machine;
use crate::nightly;
use crate::paths::Paths;
use crate::process;
use crate::project::{self, Found, GlobalSettings, Project};
use crate::records;
use crate::settings;
use crate::switch;
use crate::trust;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const CHECK_EVERY: Duration = Duration::from_secs(2);
const CHECK_NIGHTLY_EVERY: Duration = Duration::from_secs(30);
/// A session that stops sooner than this counts as a failed start.
const QUICK_EXIT: Duration = Duration::from_secs(10);
const FIRST_RETRY_WAIT: Duration = Duration::from_secs(5);
const LONGEST_RETRY_WAIT: Duration = Duration::from_secs(300);
/// How long a session gets to shut down before it's forced.
const STOP_WAIT: Duration = Duration::from_secs(10);

/// Every session Axon looks after, matched to the folders in `~/.axon`.
#[derive(Default)]
struct Supervisor {
    sessions: Vec<Session>,
    /// Problems already shown, so they aren't repeated on every check.
    reported: Vec<String>,
}

struct Session {
    project: Project,
    child: Option<Child>,
    /// Which folder the last start used, to notice if it's been replaced by a
    /// new one with the same name.
    folder: Option<FolderId>,
    started_at: Instant,
    next_start: Instant,
    /// Failed starts in a row. Each one doubles the wait before the next try.
    failures: u32,
    /// Already said that this project is waiting to be trusted.
    waiting_for_trust: bool,
    /// Set once the project is removed or turned off: when to force its session
    /// to stop.
    stop_by: Option<Instant>,
    /// Set while the session closes for `axon restart`: when to force it.
    restart_by: Option<Instant>,
    /// Set while the session closes for a handoff: the notes to pass on, and
    /// when to force it.
    handing_off: Option<(Vec<PathBuf>, Instant)>,
}

/// The disk and inode number, which stay the same for as long as a folder
/// exists.
type FolderId = (u64, u64);

fn folder_id(dir: &Path) -> std::io::Result<FolderId> {
    fs::metadata(dir).map(|meta| (meta.dev(), meta.ino()))
}

/// The name shown in Claude, such as `[axon:laptop] site`. It tells Axon's
/// sessions apart from others, and from Axon on other computers.
pub fn session_name(machine: &str, project: &str) -> String {
    match machine {
        "" => format!("[axon] {project}"),
        machine => format!("[axon:{machine}] {project}"),
    }
}

/// Says what Axon is doing. Unlike `eprintln!`, this doesn't crash when nobody
/// can read it any more, which would leave every session without Axon.
pub fn log(message: &str) {
    let _ = writeln!(std::io::stderr(), "{message}");
}

/// Makes sure only one Axon runs at a time, since two would start every session
/// twice. The lock lasts until the returned file is closed.
pub fn lock(paths: &Paths) -> Result<File, String> {
    let path = paths.lock_file();
    let file = File::create(&path).map_err(|e| format!("can't create {}: {e}", path.display()))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(_) => Err("Axon is already running. To see how it's doing: axon".into()),
    }
}

/// Keeps one `claude remote-control` session running per project, and picks up
/// projects as they're added to or removed from `~/.axon`. Never returns.
pub fn run(paths: &Paths) -> ! {
    let machine = machine::name(&paths.machine_name()).unwrap_or_else(|| {
        log("can't find this computer's name, so session names won't show it");
        String::new()
    });
    let mut supervisor = Supervisor::default();
    // Not right away, since no session is running yet and it would find nothing
    // to do for the whole night.
    let mut next_nightly_check = Instant::now() + CHECK_NIGHTLY_EVERY;
    loop {
        // Settings it can't read are already reported below.
        if Instant::now() >= next_nightly_check && GlobalSettings::read(paths).is_ok() {
            next_nightly_check = Instant::now() + CHECK_NIGHTLY_EVERY;
            if let Err(e) = nightly::run_if_due(paths) {
                log(&format!("nightly restart: {e}"));
            }
        }
        supervisor.update(project::load_all(paths));
        for session in &mut supervisor.sessions {
            session.check(paths, &machine);
        }
        supervisor.sessions.retain(|s| !s.is_finished());
        thread::sleep(CHECK_EVERY);
    }
}

impl Supervisor {
    /// Matches the sessions to the projects found in `~/.axon`.
    fn update(&mut self, found: Result<Found, String>) {
        let Found {
            projects,
            turned_off,
            problems,
        } = found.unwrap_or_else(|e| Found {
            projects: Vec::new(),
            turned_off: Vec::new(),
            problems: vec![e],
        });
        for problem in &problems {
            if !self.reported.contains(problem) {
                log(problem);
            }
        }
        self.reported = problems;

        // Only a missing or replaced folder means the project was removed. One
        // that can't be read may just be in the middle of an edit, so leave it
        // running. A replaced project is added again once its old session ends.
        for session in &mut self.sessions {
            let dir = &session.project.dir;
            let removed = match folder_id(dir) {
                Ok(id) => session.folder.is_some_and(|started_in| started_in != id),
                Err(e) => e.kind() == ErrorKind::NotFound,
            };
            if removed {
                session.stop("project removed");
            } else if turned_off.contains(&session.project.name) {
                session.stop("turned off");
            }
        }

        for project in projects {
            let session = self
                .sessions
                .iter_mut()
                .find(|s| s.project.name == project.name);
            match session {
                // The code folders may have changed. The next start uses them.
                Some(session) => session.project = project,
                // Turned back on, it's added again like a new project.
                None if turned_off.contains(&project.name) => {}
                None => self.sessions.push(Session::new(project)),
            }
        }
    }
}

impl Session {
    fn new(project: Project) -> Self {
        let now = Instant::now();
        // From an earlier start. It's written again if it's still true.
        let _ = fs::remove_file(records::failure(&project.dir));
        // It may have been turned off and on again right after a handoff.
        let wait = handoff::time_until_fresh_start(&project.dir);
        Session {
            project,
            child: None,
            folder: None,
            started_at: now,
            next_start: now + wait,
            failures: 0,
            waiting_for_trust: false,
            stop_by: None,
            handing_off: None,
            restart_by: None,
        }
    }

    /// Asks the session to shut down for good.
    fn stop(&mut self, reason: &str) {
        if self.stop_by.is_some() {
            return;
        }
        self.stop_by = Some(Instant::now() + STOP_WAIT);
        self.say(&format!("{reason}, stopping its session"));
        self.ask_to_stop();
    }

    fn ask_to_stop(&self) {
        if let Some(child) = &self.child {
            // Rust can only force a program to stop. `kill` asks it to, which
            // lets Claude disconnect cleanly. If this fails, STOP_WAIT covers it.
            let _ = Command::new("kill").arg(child.id().to_string()).status();
        }
    }

    /// Whether the session was told to stop, and has.
    fn is_finished(&self) -> bool {
        self.stop_by.is_some() && self.child.is_none()
    }

    fn check(&mut self, paths: &Paths, machine: &str) {
        self.check_handoff();
        self.check_restart();
        match &mut self.child {
            None => {
                if self.stop_by.is_none()
                    && Instant::now() >= self.next_start
                    && self.is_trusted(&paths.claude_json())
                {
                    self.start(machine);
                }
            }
            Some(child) => match child.try_wait() {
                Ok(None) => {
                    let force_at = self
                        .stop_by
                        .or(self.restart_by)
                        .or(self.handing_off.as_ref().map(|(_, time)| *time));
                    if force_at.is_some_and(|time| Instant::now() >= time) {
                        let _ = child.kill();
                    }
                    if self.failures > 0 && self.started_at.elapsed() >= QUICK_EXIT {
                        self.failures = 0;
                        self.forget_failure();
                    }
                }
                Ok(Some(status)) => {
                    self.child = None;
                    if self.stop_by.is_some() {
                        self.say(&format!("stopped ({status})"));
                    } else if let Some((notes, _)) = self.handing_off.take() {
                        self.start_fresh(paths, &notes);
                    } else if self.restart_by.take().is_some() {
                        self.next_start = Instant::now();
                    } else {
                        self.stopped(&status.to_string());
                    }
                }
                Err(e) => self.say(&format!("can't check session: {e}")),
            },
        }
    }

    /// Does what `axon restart <project>` asked for.
    fn check_restart(&mut self) {
        if self.stop_by.is_some() || self.handing_off.is_some() {
            return;
        }
        if fs::remove_file(records::restart_request(&self.project.dir)).is_err() {
            return;
        }
        self.say("restarting, as you asked");
        self.failures = 0;
        self.forget_failure();
        self.next_start = Instant::now() + handoff::time_until_fresh_start(&self.project.dir);
        if self.child.is_some() {
            self.restart_by = Some(Instant::now() + STOP_WAIT);
            self.ask_to_stop();
        }
    }

    fn forget_failure(&self) {
        let _ = fs::remove_file(records::failure(&self.project.dir));
    }

    /// Closes the session once its handoff notes are ready.
    fn check_handoff(&mut self) {
        if self.child.is_none()
            || self.stop_by.is_some()
            || self.restart_by.is_some()
            || self.handing_off.is_some()
        {
            return;
        }
        match handoff::progress(&self.project.dir) {
            Progress::Nothing => {}
            Progress::Ready(notes) => {
                self.say("got its handoff, closing");
                self.handing_off = Some((notes, Instant::now() + STOP_WAIT));
                self.ask_to_stop();
            }
            Progress::TooLate => {
                handoff::cancel(&self.project.dir);
                self.say("got no handoff in time, so its conversation stays open and it stays on");
            }
        }
    }

    fn start_fresh(&mut self, paths: &Paths, notes: &[PathBuf]) {
        self.failures = 0;
        if handoff::off_file(&self.project.dir).exists()
            && let Err(e) = switch::set_enabled(&self.project.dir, false)
        {
            self.say(&format!("can't turn it off: {e}"));
        }
        match handoff::switch(paths, &self.project.dir, notes) {
            Ok(()) => {
                self.say("closed. The next start opens a new conversation, in about 3 minutes if it's on");
                self.next_start =
                    Instant::now() + handoff::time_until_fresh_start(&self.project.dir);
            }
            Err(e) => {
                self.say(&format!(
                    "handoff failed, going back to the old conversation: {e}"
                ));
                self.next_start = Instant::now();
            }
        }
    }

    /// Claude refuses to start in a folder it doesn't trust, so wait instead
    /// of failing over and over. `axon new` creates the folder before it asks
    /// about trust, so new projects often wait here for a moment.
    fn is_trusted(&mut self, claude_json: &Path) -> bool {
        // If trust can't be checked, let Claude decide.
        let trusted = trust::is_trusted(claude_json, &self.project.dir).unwrap_or(true);
        if !trusted && !self.waiting_for_trust {
            self.say(&format!(
                "waiting for Claude Code to trust {}",
                self.project.dir.display()
            ));
        }
        self.waiting_for_trust = !trusted;
        trusted
    }

    fn start(&mut self, machine: &str) {
        match folder_id(&self.project.dir) {
            Ok(id) => self.folder = Some(id),
            Err(e) => return self.failed(&format!("can't open its folder: {e}")),
        }
        // Left over from an Axon that died, or started by hand. Two in one
        // folder get in each other's way, and Claude may archive conversations.
        if process::is_served(&self.project.dir) {
            return self.failed(
                "another `claude remote-control` is already running in its folder. Stop that one first",
            );
        }
        if let Err(e) = records::move_old(&self.project.dir) {
            return self.failed(&e);
        }
        handoff::drop_old_request(&self.project.dir);
        if let Err(e) = settings::sync(&self.project) {
            return self.failed(&e);
        }
        let log = match self.open_log() {
            Ok(log) => log,
            Err(e) => return self.failed(&format!("can't open its log: {e}")),
        };
        let log_for_errors = match log.try_clone() {
            Ok(copy) => copy,
            Err(e) => return self.failed(&format!("can't write to its log: {e}")),
        };

        // A plain start brings back every session this project had. Don't use
        // `--continue`: it brings back only the first, even if it was archived.
        let mut command = Command::new("claude");
        // The manager has no journal, so its hooks have nothing to do. Clear
        // the other variable in case Axon itself was started from a session.
        if self.project.name == project::MANAGER {
            command
                .env_remove(project::PROJECT_VARIABLE)
                .env(project::MANAGER_VARIABLE, "1");
        } else {
            command
                .env_remove(project::MANAGER_VARIABLE)
                .env(project::PROJECT_VARIABLE, &self.project.name);
        }
        let child = command
            .args(["remote-control", "--name"])
            .arg(session_name(machine, &self.project.name))
            .current_dir(&self.project.dir)
            .stdin(Stdio::null())
            .stdout(log)
            .stderr(log_for_errors)
            .spawn();

        match child {
            Ok(child) => {
                self.say(&format!("started in {}", self.project.dir.display()));
                self.child = Some(child);
                self.started_at = Instant::now();
            }
            Err(e) => self.failed(&format!("can't start claude: {e}")),
        }
    }

    fn stopped(&mut self, status: &str) {
        self.say(&format!("stopped ({status})"));

        if self.started_at.elapsed() >= QUICK_EXIT {
            self.failures = 0;
            self.next_start = Instant::now();
        } else {
            self.failed("stopped right after starting");
        }
    }

    fn failed(&mut self, reason: &str) {
        self.failures += 1;
        let wait = FIRST_RETRY_WAIT
            .saturating_mul(1 << (self.failures - 1).min(16))
            .min(LONGEST_RETRY_WAIT);
        self.say(&format!("{reason}, trying again in {}s", wait.as_secs()));
        self.next_start = Instant::now() + wait;
        // `axon list` runs separately, so tell it why.
        let _ = fs::create_dir_all(records::state(&self.project.dir))
            .and_then(|_| fs::write(records::failure(&self.project.dir), reason));
    }

    fn open_log(&self) -> std::io::Result<File> {
        let path = records::log(&self.project.dir);
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        OpenOptions::new().create(true).append(true).open(path)
    }

    fn say(&self, message: &str) {
        log(&format!("[{}] {message}", self.project.name));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir::TestDir;

    fn names(supervisor: &Supervisor) -> Vec<&str> {
        supervisor
            .sessions
            .iter()
            .map(|s| s.project.name.as_str())
            .collect()
    }

    #[test]
    fn update_follows_the_folders_in_axon_dir() {
        let root = TestDir::new("supervisor");
        let paths = Paths::new(root.to_path_buf());
        let axon_dir = &paths.axon_dir;
        fs::create_dir_all(root.join("code")).unwrap();
        let add = |name: &str| {
            let dir = axon_dir.join(name);
            fs::create_dir_all(&dir).unwrap();
            let file = dir.join(project::WORKSPACE_FILE);
            fs::write(&file, r#"{"folders": [{"path": "../../code"}]}"#).unwrap();
            file
        };
        let mut supervisor = Supervisor::default();

        let one = add("one");
        supervisor.update(project::load_all(&paths));
        assert_eq!(names(&supervisor), ["one"]);

        add("two");
        supervisor.update(project::load_all(&paths));
        assert_eq!(names(&supervisor), ["one", "two"]);

        // A broken workspace file doesn't stop a session.
        fs::write(&one, "{").unwrap();
        supervisor.update(project::load_all(&paths));
        assert!(supervisor.sessions.iter().all(|s| s.stop_by.is_none()));

        fs::remove_dir_all(axon_dir.join("one")).unwrap();
        supervisor.update(project::load_all(&paths));
        supervisor.sessions.retain(|s| !s.is_finished());
        assert_eq!(names(&supervisor), ["two"]);

        // A folder replaced by a new one with the same name counts as removed.
        let two = axon_dir.join("two");
        supervisor.sessions[0].folder = Some(folder_id(&two).unwrap());
        fs::rename(&two, axon_dir.join("old")).unwrap();
        add("two");
        supervisor.update(project::load_all(&paths));
        assert!(supervisor.sessions[0].stop_by.is_some());

        supervisor.sessions.clear();
        fs::remove_dir_all(axon_dir.join("old")).unwrap();

        // One that's off gets no session, and turning it on adds it again.
        supervisor.sessions.clear();
        let off = two.join(project::SETTINGS_FILE);
        supervisor.update(project::load_all(&paths));
        fs::write(&off, r#"{"sessionEnabled": false}"#).unwrap();
        let workspace = two.join(project::WORKSPACE_FILE);
        let text = fs::read_to_string(&workspace).unwrap();
        fs::write(&workspace, "{").unwrap();
        supervisor.update(project::load_all(&paths));
        fs::write(&workspace, text).unwrap();
        assert!(supervisor.sessions[0].stop_by.is_some());
        supervisor.sessions.retain(|s| !s.is_finished());
        supervisor.update(project::load_all(&paths));
        assert!(supervisor.sessions.is_empty());
        fs::remove_file(&off).unwrap();
        supervisor.update(project::load_all(&paths));
        assert_eq!(names(&supervisor), ["two"]);
    }

    #[test]
    fn session_name_shows_the_machine() {
        assert_eq!(session_name("laptop", "site"), "[axon:laptop] site");
        assert_eq!(session_name("", "site"), "[axon] site");
    }

    #[test]
    fn a_restart_forgets_the_old_failure() {
        let dir = TestDir::new("restart");
        let mut session = Session::new(Project {
            name: "site".into(),
            dir: dir.to_path_buf(),
            code_dirs: Vec::new(),
        });
        session.failed("test");
        assert!(records::failure(&dir).exists());
        fs::write(records::restart_request(&dir), "").unwrap();
        session.check_restart();
        assert!(!records::failure(&dir).exists());
        assert!(!records::restart_request(&dir).exists());
        assert!(session.next_start <= Instant::now());
    }

    #[test]
    fn waits_only_after_a_quick_stop() {
        let mut session = Session::new(Project {
            name: "site".into(),
            dir: "/nowhere".into(),
            code_dirs: Vec::new(),
        });
        session.stopped("test");
        assert!(session.next_start > Instant::now());

        // Each failure in a row waits longer, up to a limit.
        let wait = |session: &Session| session.next_start - Instant::now();
        let first = wait(&session);
        session.stopped("test");
        assert!(wait(&session) > first);
        for _ in 0..70 {
            session.stopped("test");
        }
        assert!(wait(&session) <= LONGEST_RETRY_WAIT);

        session.started_at = Instant::now() - QUICK_EXIT;
        session.stopped("test");
        assert!(session.next_start <= Instant::now());
        assert_eq!(session.failures, 0);
    }
}
