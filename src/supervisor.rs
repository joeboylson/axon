use crate::paths::Paths;
use crate::project::{self, Found, Project};
use crate::settings;
use crate::trust;
use std::fs::{self, File, OpenOptions};
use std::io::ErrorKind;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// Each session's output, inside the project's own folder.
const LOG_FILE: &str = "logs/axon.log";

const CHECK_EVERY: Duration = Duration::from_secs(2);
/// A session that stops sooner than this counts as a failed start.
const QUICK_EXIT: Duration = Duration::from_secs(10);
const FIRST_RETRY_WAIT: Duration = Duration::from_secs(5);
const LONGEST_RETRY_WAIT: Duration = Duration::from_secs(300);
/// Failed starts in a row before giving up on the last conversation. With the
/// waits above that's a bit over a minute, enough for a short network outage.
const RESUME_TRIES: u32 = 5;
/// How long a removed project's session gets to shut down before it's forced.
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
    /// Pick the last conversation back up on the next start.
    resume: bool,
    /// Failed starts in a row. Each one doubles the wait before the next try.
    failures: u32,
    /// Already said that this project is waiting to be trusted.
    waiting_for_trust: bool,
    /// Set once the project is removed: when to force its session to stop.
    stop_by: Option<Instant>,
}

/// The disk and inode number, which stay the same for as long as a folder
/// exists.
type FolderId = (u64, u64);

fn folder_id(dir: &Path) -> std::io::Result<FolderId> {
    fs::metadata(dir).map(|meta| (meta.dev(), meta.ino()))
}

/// The name shown in Claude, such as `[axon:laptop] site`. It tells Axon's
/// sessions apart from others, and from Axon on other computers.
fn session_name(machine: &str, project: &str) -> String {
    match machine.trim() {
        "" => format!("[axon] {project}"),
        machine => format!("[axon:{machine}] {project}"),
    }
}

/// Keeps one `claude remote-control` session running per project, and picks up
/// projects as they're added to or removed from `~/.axon`. Never returns.
pub fn run(paths: &Paths) -> ! {
    let claude_json = paths.claude_json();
    let machine = fs::read_to_string(paths.machine_name()).unwrap_or_default();
    let mut supervisor = Supervisor::default();
    loop {
        supervisor.update(project::load_all(paths));
        for session in &mut supervisor.sessions {
            session.check(&claude_json, &machine);
        }
        supervisor.sessions.retain(|s| !s.is_finished());
        thread::sleep(CHECK_EVERY);
    }
}

impl Supervisor {
    /// Matches the sessions to the projects found in `~/.axon`.
    fn update(&mut self, found: Result<Found, String>) {
        let Found { projects, problems } = found.unwrap_or_else(|e| Found {
            projects: Vec::new(),
            problems: vec![e],
        });
        for problem in &problems {
            if !self.reported.contains(problem) {
                eprintln!("{problem}");
            }
        }
        self.reported = problems;

        // Only a missing or replaced folder means the project was removed. One
        // that can't be read may just be in the middle of an edit, so leave it
        // running. A replaced project is added again once its old session ends.
        for session in &mut self.sessions {
            let removed = match folder_id(&session.project.dir) {
                Ok(id) => session.folder.is_some_and(|started_in| started_in != id),
                Err(e) => e.kind() == ErrorKind::NotFound,
            };
            if removed {
                session.stop();
            }
        }

        for project in projects {
            match self
                .sessions
                .iter_mut()
                .find(|s| s.project.name == project.name)
            {
                // The code folders may have changed. The next start uses them.
                Some(session) => session.project = project,
                None => self.sessions.push(Session::new(project)),
            }
        }
    }
}

impl Session {
    fn new(project: Project) -> Self {
        let now = Instant::now();
        Session {
            project,
            child: None,
            folder: None,
            started_at: now,
            next_start: now,
            resume: false,
            failures: 0,
            waiting_for_trust: false,
            stop_by: None,
        }
    }

    /// Asks the session to shut down, because its project was removed.
    fn stop(&mut self) {
        if self.stop_by.is_some() {
            return;
        }
        self.stop_by = Some(Instant::now() + STOP_WAIT);
        self.say("project removed, stopping its session");
        if let Some(child) = &self.child {
            // Rust can only force a program to stop. `kill` asks it to, which
            // lets Claude disconnect cleanly. If this fails, STOP_WAIT covers it.
            let _ = Command::new("kill").arg(child.id().to_string()).status();
        }
    }

    /// Whether the project was removed and its session is gone.
    fn is_finished(&self) -> bool {
        self.stop_by.is_some() && self.child.is_none()
    }

    fn check(&mut self, claude_json: &Path, machine: &str) {
        match &mut self.child {
            None => {
                if self.stop_by.is_none()
                    && Instant::now() >= self.next_start
                    && self.is_trusted(claude_json)
                {
                    self.start(machine);
                }
            }
            Some(child) => match child.try_wait() {
                Ok(None) => {
                    if self.stop_by.is_some_and(|time| Instant::now() >= time) {
                        let _ = child.kill();
                    }
                }
                Ok(Some(status)) => {
                    self.child = None;
                    if self.stop_by.is_some() {
                        self.say(&format!("stopped ({status})"));
                    } else {
                        self.stopped(&status.to_string());
                    }
                }
                Err(e) => self.say(&format!("can't check session: {e}")),
            },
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
        if let Err(e) = settings::sync(&self.project) {
            return self.failed(&e);
        }
        let log = match self.open_log() {
            Ok(log) => log,
            Err(e) => return self.failed(&format!("can't open {LOG_FILE}: {e}")),
        };
        let log_for_errors = match log.try_clone() {
            Ok(copy) => copy,
            Err(e) => return self.failed(&format!("can't write to {LOG_FILE}: {e}")),
        };

        let mut command = Command::new("claude");
        command
            .args(["remote-control", "--name"])
            .arg(session_name(machine, &self.project.name))
            .current_dir(&self.project.dir)
            .stdin(Stdio::null())
            .stdout(log)
            .stderr(log_for_errors);
        if self.resume {
            command.arg("--continue");
        }

        match command.spawn() {
            Ok(child) => {
                let how = if self.resume { "resumed" } else { "started" };
                self.say(&format!("{how} in {}", self.project.dir.display()));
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
            self.resume = true;
            self.next_start = Instant::now();
        } else {
            self.failed("stopped right after starting");
            // `--continue` also fails when there's nothing recent to pick back
            // up. That looks the same as a network outage, so try for a while
            // before starting a fresh conversation.
            if self.resume && self.failures >= RESUME_TRIES {
                self.say("can't pick up the last conversation, starting a new one");
                self.resume = false;
                self.next_start = Instant::now();
            }
        }
    }

    fn failed(&mut self, reason: &str) {
        self.failures += 1;
        let wait = FIRST_RETRY_WAIT
            .saturating_mul(1 << (self.failures - 1).min(16))
            .min(LONGEST_RETRY_WAIT);
        self.say(&format!("{reason}, trying again in {}s", wait.as_secs()));
        self.next_start = Instant::now() + wait;
    }

    fn open_log(&self) -> std::io::Result<File> {
        let path = self.project.dir.join(LOG_FILE);
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        OpenOptions::new().create(true).append(true).open(path)
    }

    fn say(&self, message: &str) {
        eprintln!("[{}] {message}", self.project.name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(supervisor: &Supervisor) -> Vec<&str> {
        supervisor
            .sessions
            .iter()
            .map(|s| s.project.name.as_str())
            .collect()
    }

    #[test]
    fn update_follows_the_folders_in_axon_dir() {
        let root =
            std::env::temp_dir().join(format!("axon-supervisor-test-{}", std::process::id()));
        let paths = Paths::new(root.clone());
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

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn session_name_shows_the_machine() {
        assert_eq!(session_name("laptop\n", "site"), "[axon:laptop] site");
        assert_eq!(session_name("", "site"), "[axon] site");
    }

    #[test]
    fn keeps_trying_to_resume_before_starting_fresh() {
        let mut session = Session::new(Project {
            name: "site".into(),
            dir: "/nowhere".into(),
            code_dirs: Vec::new(),
        });
        session.resume = true;
        for _ in 1..RESUME_TRIES {
            session.started_at = Instant::now();
            session.stopped("test");
            assert!(session.resume);
            assert!(session.next_start > Instant::now());
        }
        session.started_at = Instant::now();
        session.stopped("test");
        assert!(!session.resume);
        assert!(session.next_start <= Instant::now());
    }
}
