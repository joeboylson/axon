//! Runs the real Axon with a stand-in for Claude, in a home folder of its own.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

const AXON: &str = env!("CARGO_BIN_EXE_axon");

/// Notes down how it was started, and has a file in `open` while it runs.
const CLAUDE: &str = r#"#!/bin/sh
name=$(basename "$PWD")
echo "$name ${AXON_PROJECT-unset} ${AXON_MANAGER-unset} $*" >> "$HOME/started"
file="$HOME/open/$name.$$"
: > "$file"
trap 'rm "$file"; exit 0' TERM
while :; do sleep 0.1; done
"#;

struct Home {
    dir: PathBuf,
    axon: Option<Child>,
}

impl Home {
    fn new(name: &str) -> Self {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
        let _ = fs::remove_dir_all(&dir);
        for folder in ["bin", "open", "code", ".axon"] {
            fs::create_dir_all(dir.join(folder)).unwrap();
        }
        let claude = dir.join("bin/claude");
        fs::write(&claude, CLAUDE).unwrap();
        fs::set_permissions(&claude, fs::Permissions::from_mode(0o755)).unwrap();
        Home { dir, axon: None }
    }

    fn command(&self, args: &[&str]) -> Command {
        let path = std::env::var("PATH").unwrap();
        let mut command = Command::new(AXON);
        command
            .args(args)
            .env("HOME", &self.dir)
            .env("PATH", format!("{}:{path}", self.dir.join("bin").display()))
            // As if this ran in a session, which must not leak into others.
            .env("AXON_PROJECT", "leaked")
            .env("AXON_MANAGER", "leaked")
            .stdin(Stdio::null());
        command
    }

    /// Runs a command, and returns whether it worked and what it printed.
    fn run(&self, args: &[&str]) -> (bool, String) {
        let output = self.command(args).output().unwrap();
        let text = [output.stdout, output.stderr].concat();
        (output.status.success(), String::from_utf8(text).unwrap())
    }

    /// Makes a project by hand, which nobody has trusted yet.
    fn add(&self, name: &str) {
        let dir = self.dir.join(".axon").join(name);
        fs::create_dir_all(&dir).unwrap();
        // Comments are allowed here.
        let text = "{ // mine\n \"folders\": [{\"path\": \"../../code\"}] }";
        fs::write(dir.join("axon.code-workspace"), text).unwrap();
    }

    fn trust_all(&self) {
        let trusted = r#"{"hasTrustDialogAccepted": true}"#;
        let axon = fs::canonicalize(self.dir.join(".axon")).unwrap();
        let text = format!(r#"{{"projects": {{"{}": {trusted}}}}}"#, axon.display());
        fs::write(self.dir.join(".claude.json"), text).unwrap();
    }

    fn start_axon(&mut self) {
        let log = fs::File::options()
            .create(true)
            .append(true)
            .open(self.dir.join("axon.log"))
            .unwrap();
        self.axon = Some(self.command(&[]).stderr(log).spawn().unwrap());
    }

    fn kill_axon(&mut self) {
        let mut axon = self.axon.take().unwrap();
        axon.kill().unwrap();
        axon.wait().unwrap();
    }

    fn open(&self, name: &str) -> usize {
        let start = format!("{name}.");
        fs::read_dir(self.dir.join("open"))
            .unwrap()
            .filter(|file| {
                let file = file.as_ref().unwrap().file_name();
                file.to_str().unwrap().starts_with(&start)
            })
            .count()
    }

    fn wait_for(&self, what: &str, check: impl Fn() -> bool) {
        for _ in 0..150 {
            if check() {
                return;
            }
            sleep(Duration::from_millis(100));
        }
        panic!(
            "{what} didn't happen. Axon said:\n{}",
            self.read("axon.log")
        );
    }

    fn read(&self, file: &str) -> String {
        fs::read_to_string(self.dir.join(file)).unwrap_or_default()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        if let Some(axon) = &mut self.axon {
            let _ = axon.kill();
            let _ = axon.wait();
        }
        for file in fs::read_dir(self.dir.join("open")).into_iter().flatten() {
            let name = file.unwrap().file_name();
            let id = Path::new(&name).extension().unwrap().to_owned();
            let _ = Command::new("kill").arg(id).status();
        }
    }
}

#[test]
fn keeps_one_session_per_project() {
    let mut home = Home::new("supervisor");
    home.add("site");
    home.add("shop");
    fs::write(home.dir.join(".claude.json"), "{}").unwrap();
    home.start_axon();
    home.wait_for("waiting for trust", || {
        home.read("axon.log")
            .contains("waiting for Claude Code to trust")
    });
    assert_eq!(home.open("site"), 0, "started without trust");
    let (_, text) = home.run(&["on", "site"]);
    assert!(text.contains("trusts its folder"), "{text}");

    home.trust_all();
    home.wait_for("both sessions", || {
        home.open("site") == 1 && home.open("shop") == 1
    });
    let started = home.read("started");
    let line = started.lines().find(|l| l.starts_with("site ")).unwrap();
    assert!(
        line.starts_with("site site unset remote-control --name [axon"),
        "{line}"
    );
    assert!(line.ends_with("] site"), "{line}");

    // A second Axon has to stop by itself.
    let mut second = home.command(&[]).stderr(Stdio::piped()).spawn().unwrap();
    for _ in 0..50 {
        if second.try_wait().unwrap().is_some() {
            break;
        }
        sleep(Duration::from_millis(100));
    }
    let _ = second.kill();
    let output = second.wait_with_output().unwrap();
    let text = String::from_utf8(output.stderr).unwrap();
    assert!(text.contains("already running"), "{text}");

    let (ok, text) = home.run(&["off", "site"]);
    assert!(ok, "{text}");
    home.wait_for("site stopping", || home.open("site") == 0);
    assert!(home.run(&["list"]).1.contains("site)  [off]"));
    assert_eq!(home.run(&["on", "site"]).1, "✔ site is on\n");
    home.wait_for("site starting again", || home.open("site") == 1);

    let (ok, text) = home.run(&["journal", "ask"]);
    assert!(ok && !text.contains('✔'), "claimed to ask: {text}");

    // Axon alone dies. The next one must not start everything twice.
    home.kill_axon();
    let (_, text) = home.run(&["off", "shop"]);
    assert!(text.contains("Axon isn't running"), "{text}");
    home.run(&["on", "shop"]);
    fs::write(home.dir.join("axon.log"), "").unwrap();
    home.start_axon();
    home.wait_for("noticing the old sessions", || {
        home.read("axon.log")
            .matches("already running in its folder")
            .count()
            >= 2
    });
    assert_eq!((home.open("site"), home.open("shop")), (1, 1));
}

#[test]
fn carries_on_when_nobody_reads_its_output() {
    let mut home = Home::new("closed-output");
    home.trust_all();
    let mut axon = home.command(&[]).stderr(Stdio::piped()).spawn().unwrap();
    drop(axon.stderr.take());
    home.axon = Some(axon);
    home.add("site");
    home.wait_for("a session", || home.open("site") == 1);
    home.add("shop");
    home.wait_for("another session", || home.open("shop") == 1);
    assert!(home.axon.as_mut().unwrap().try_wait().unwrap().is_none());
}
