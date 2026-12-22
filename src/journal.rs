//! `axon journal`: short progress lines that Claude writes as it works, so the
//! next session, the manager and the user can see what happened.

use crate::hook;
use crate::paths::Paths;
use crate::project::{self, MANAGER, PROJECT_VARIABLE, find_dir};
use crate::supervisor;
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

const LONGEST_LINE: usize = 80;

pub fn file(dir: &Path) -> PathBuf {
    dir.join("journal.md")
}

/// Adds a line to the journal of the project this session belongs to.
pub fn add(paths: &Paths, text: &str) -> Result<(), String> {
    let name = std::env::var(PROJECT_VARIABLE)
        .map_err(|_| "only a session started by Axon can add to a journal".to_string())?;
    add_line(&find_dir(paths, &name)?, text)?;
    println!("✔ added to the {name} journal");
    Ok(())
}

fn add_line(dir: &Path, text: &str) -> Result<(), String> {
    let text = text.trim();
    let length = text.chars().count();
    if text.is_empty() || text.contains('\n') {
        return Err("a journal entry is one line of text".into());
    }
    if length > LONGEST_LINE {
        return Err(format!(
            "that's {length} characters, and a journal entry can have {LONGEST_LINE}. Shorten it"
        ));
    }
    let path = file(dir);
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .and_then(|mut file| file.write_all(format!("{}  {text}\n", now()?).as_bytes()))
        .map_err(|e| format!("can't write {}: {e}", path.display()))
}

/// The local date and time. Rust can't tell the time zone by itself.
fn now() -> std::io::Result<String> {
    let output = Command::new("date").arg("+%F %H:%M").output()?;
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// The last `count` lines, or nothing if there's no journal yet.
pub fn last_lines(dir: &Path, count: usize) -> Result<String, String> {
    let path = file(dir);
    let text = match fs::read_to_string(&path) {
        Err(e) if e.kind() == ErrorKind::NotFound => String::new(),
        other => other.map_err(|e| format!("can't read {}: {e}", path.display()))?,
    };
    let lines: Vec<&str> = text.lines().collect();
    Ok(lines[lines.len().saturating_sub(count)..].join("\n"))
}

/// How long ago the last line was added, if there is a journal.
pub fn age(dir: &Path) -> Option<Duration> {
    let changed = fs::metadata(file(dir)).ok()?.modified().ok()?;
    // A clock that was set back counts as "just now".
    Some(changed.elapsed().unwrap_or_default())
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
    let mut asked = false;
    for project in projects(paths)? {
        if only.is_some_and(|name| name != project.name) {
            continue;
        }
        if supervisor::is_running(paths, &project.dir) {
            hook::ask(
                &project.dir,
                "Add a line to the journal now with `axon journal add`, saying where things stand. Then carry on with what you were doing, if anything.",
            )?;
            println!("✔ asked {}", project.name);
            asked = true;
        } else {
            println!("  {} isn't running, so it wasn't asked", project.name);
        }
    }
    if asked {
        println!("New lines show up in `axon journal` in a minute or so.");
    }
    Ok(())
}

fn projects(paths: &Paths) -> Result<Vec<project::Project>, String> {
    let mut projects = project::load_all(paths)?.projects;
    projects.retain(|project| project.name != MANAGER);
    Ok(projects)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_short_single_lines_and_refuses_the_rest() {
        let dir = std::env::temp_dir().join(format!("axon-journal-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();

        assert_eq!(last_lines(&dir, 5).unwrap(), "");
        assert!(age(&dir).is_none());
        // 80 characters, though more than 80 bytes.
        add_line(&dir, &"é".repeat(80)).unwrap();
        for bad in ["", "  ", "two\nlines", &"x".repeat(81)] {
            assert!(add_line(&dir, bad).is_err(), "allowed {bad:?}");
        }
        add_line(&dir, "second").unwrap();
        add_line(&dir, "third").unwrap();

        let last = last_lines(&dir, 2).unwrap();
        assert_eq!(last.lines().count(), 2);
        assert!(last.ends_with("  third"));
        assert_eq!(last_lines(&dir, 9).unwrap().lines().count(), 3);

        fs::remove_dir_all(&dir).unwrap();
    }
}
