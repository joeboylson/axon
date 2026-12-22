use crate::project::Project;
use crate::settings;
use std::fs::{self, File, OpenOptions};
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

struct Session {
    project: Project,
    child: Option<Child>,
    started_at: Instant,
    next_start: Instant,
    /// Pick the last conversation back up on the next start.
    resume: bool,
    /// Failed starts in a row. Each one doubles the wait before the next try.
    failures: u32,
}

/// Keeps one `claude remote-control` session running per project. Never returns.
pub fn run(projects: Vec<Project>) -> ! {
    let now = Instant::now();
    let mut sessions: Vec<Session> = projects
        .into_iter()
        .map(|project| Session {
            project,
            child: None,
            started_at: now,
            next_start: now,
            resume: false,
            failures: 0,
        })
        .collect();

    loop {
        for session in &mut sessions {
            session.check();
        }
        thread::sleep(CHECK_EVERY);
    }
}

impl Session {
    fn check(&mut self) {
        match &mut self.child {
            None => {
                if Instant::now() >= self.next_start {
                    self.start();
                }
            }
            Some(child) => match child.try_wait() {
                Ok(None) => {}
                Ok(Some(status)) => {
                    self.child = None;
                    self.stopped(&status.to_string());
                }
                Err(e) => self.say(&format!("can't check session: {e}")),
            },
        }
    }

    fn start(&mut self) {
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
            .args(["remote-control", "--name", &self.project.name])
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
        } else if self.resume {
            // `--continue` exits right away when there's nothing recent to
            // pick back up, so start a fresh conversation instead.
            self.resume = false;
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
