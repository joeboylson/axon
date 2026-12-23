//! `axon journal`: short progress lines that Claude writes as it works, so the
//! next session, the manager and the user can see what happened.

use crate::hook::{self, Request};
use crate::json_file;
use crate::paths::Paths;
use crate::process;
use crate::project::{self, MANAGER, PROJECT_VARIABLE, SETTINGS_FILE, Settings, find_dir};
use crate::records;
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::Path;
use std::process::Command;

const LONGEST_LINE: usize = 80;

/// Adds a line to the journal of the project this session belongs to.
pub fn add(paths: &Paths, text: &str) -> Result<(), String> {
    let name = std::env::var(PROJECT_VARIABLE)
        .map_err(|_| "only a session started by Axon can add to a journal".to_string())?;
    let dir = find_dir(paths, &name)?;
    // Another project's sessions would read the line as their own.
    if process::own_session().is_some_and(|id| !process::sessions_in(&dir).contains(&id)) {
        return Err(format!("this isn't a session of {name}"));
    }
    records::move_old(&dir)?;
    add_line(&dir, text)?;
    // Claude Code sets this for the commands it runs.
    if let Ok(session) = std::env::var("CLAUDE_CODE_SESSION_ID") {
        hook::mark_noted(&dir, &session)?;
    }
    println!("✔ added to the {name} journal");
    Ok(())
}

fn add_line(dir: &Path, text: &str) -> Result<(), String> {
    let text = text.trim();
    let length = text.chars().count();
    if text.is_empty() || text.contains(char::is_control) {
        return Err("a journal entry is one line of text".into());
    }
    if length > LONGEST_LINE {
        return Err(format!(
            "that's {length} characters, and a journal entry can have {LONGEST_LINE}. Shorten it"
        ));
    }
    let path = records::journal(dir);
    fs::create_dir_all(records::dir(dir))
        .and_then(|_| OpenOptions::new().create(true).append(true).open(&path))
        .and_then(|mut file| file.write_all(format!("{}  {text}\n", now("%F %H:%M")?).as_bytes()))
        .map_err(|e| format!("can't write {}: {e}", path.display()))
}

/// The local date and time. Rust can't tell the time zone by itself.
pub fn now(format: &str) -> std::io::Result<String> {
    let output = Command::new("date").arg(format!("+{format}")).output()?;
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// The last `count` lines, or nothing if there's no journal yet.
pub fn last_lines(dir: &Path, count: usize) -> Result<String, String> {
    let path = records::journal(dir);
    let text = match fs::read_to_string(&path) {
        Err(e) if e.kind() == ErrorKind::NotFound => String::new(),
        other => other.map_err(|e| format!("can't read {}: {e}", path.display()))?,
    };
    let lines: Vec<&str> = text.lines().collect();
    Ok(lines[lines.len().saturating_sub(count)..].join("\n"))
}

pub fn show(paths: &Paths, name: &str) -> Result<(), String> {
    let lines = last_lines(&find_dir(paths, name)?, 50)?;
    println!("{}", if lines.is_empty() { "(empty)" } else { &lines });
    Ok(())
}

pub fn show_all(paths: &Paths) -> Result<(), String> {
    for project in projects(paths)? {
        println!("{}", project.name);
        let lines = last_lines(&project.dir, 10)?;
        for line in if lines.is_empty() { "(empty)" } else { &lines }.lines() {
            println!("  {line}");
        }
    }
    Ok(())
}

/// Asks one project's sessions, or everyone's, to add a line now.
pub fn ask(paths: &Paths, only: Option<&str>) -> Result<(), String> {
    if let Some(name) = only {
        find_dir(paths, name)?;
    }
    let mut projects = projects(paths)?;
    if let Some(name) = only {
        projects.retain(|project| project.name == name);
        if projects.is_empty() {
            return Err(format!("can't ask {name} until its problem above is fixed"));
        }
    }
    let mut asked = false;
    for project in projects {
        if !process::is_served(&project.dir) {
            println!("  {} isn't running, so it wasn't asked", project.name);
        } else if !hook::has_listener(&project.dir) {
            println!(
                "  {} can't hear that right now. Send it a message, or run: axon restart {}",
                project.name, project.name
            );
        } else {
            hook::ask(&project.dir, Request::Journal)?;
            println!("✔ asked {}", project.name);
            asked = true;
        }
    }
    if !asked {
        return Err("no session was asked".into());
    }
    println!("New lines show up in `axon journal` in a minute or so.");
    Ok(())
}

/// Sets how often Claude has to add a line. The hooks read this every time, so
/// it works right away.
pub fn every(paths: &Paths, name: &str, minutes: &str) -> Result<(), String> {
    let dir = find_dir(paths, name)?;
    let minutes: u64 = minutes.parse().map_err(|_| {
        format!("\"{minutes}\" isn't a number of minutes. Use 30, for example, or 0 for never")
    })?;
    // Axon ignores a file it can't read, so don't claim a change to one worked.
    Settings::read(&dir)?;
    json_file::edit(&dir.join(SETTINGS_FILE), |root| {
        root.insert("journalEveryMinutes".into(), minutes.into());
        Ok(())
    })?;
    if minutes == 0 {
        println!("✔ Claude no longer has to add journal lines in {name}");
        println!(
            "  Nightly restarts skip a project with no new lines, so they may stop for {name}."
        );
    } else {
        println!("✔ Claude has to add a journal line in {name} at least every {minutes} minutes");
    }
    Ok(())
}

fn projects(paths: &Paths) -> Result<Vec<project::Project>, String> {
    let project::Found {
        mut projects,
        problems,
        ..
    } = project::load_all(paths)?;
    for problem in problems {
        eprintln!("{problem}");
    }
    projects.retain(|project| project.name != MANAGER);
    Ok(projects)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir::TestDir;

    #[test]
    fn every_changes_only_its_own_setting() {
        let home = TestDir::new("every");
        let paths = Paths::new(home.to_path_buf());
        let dir = paths.axon_dir.join("site");
        let file = dir.join(SETTINGS_FILE);
        fs::create_dir_all(&dir).unwrap();
        fs::write(&file, r#"{"sessionEnabled": false}"#).unwrap();

        every(&paths, "site", "15").unwrap();
        let settings = Settings::read(&dir).unwrap();
        assert_eq!(settings.journal_every_minutes, 15);
        assert!(!settings.session_enabled);
        every(&paths, "site", "0").unwrap();
        assert_eq!(Settings::read(&dir).unwrap().journal_every_minutes, 0);

        for bad in ["-5", "soon", "1.5", ""] {
            assert!(every(&paths, "site", bad).is_err(), "allowed {bad:?}");
        }
        assert!(every(&paths, "missing", "5").is_err());
        fs::write(&file, "{").unwrap();
        assert!(every(&paths, "site", "5").is_err());
    }

    #[test]
    fn keeps_short_single_lines_and_refuses_the_rest() {
        let dir = TestDir::new("journal");

        assert_eq!(last_lines(&dir, 5).unwrap(), "");
        // 80 characters, though more than 80 bytes.
        add_line(&dir, &"é".repeat(80)).unwrap();
        for bad in [
            "",
            "  ",
            "two\nlines",
            "a\u{1b}[2J",
            "a\rb",
            &"x".repeat(81),
        ] {
            assert!(add_line(&dir, bad).is_err(), "allowed {bad:?}");
        }
        add_line(&dir, "second").unwrap();
        add_line(&dir, "third").unwrap();

        let last = last_lines(&dir, 2).unwrap();
        assert_eq!(last.lines().count(), 2);
        assert!(last.ends_with("  third"));
        assert_eq!(last_lines(&dir, 9).unwrap().lines().count(), 3);
    }
}
