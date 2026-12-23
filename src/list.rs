//! `axon list`: every project, how it's doing, and what to do about it.

use crate::handoff;
use crate::journal;
use crate::link;
use crate::paths::Paths;
use crate::process;
use crate::project::{self, MANAGER, Project, check_code_folders};
use crate::prompt;
use crate::records;
use crate::service;
use crate::supervisor;
use crate::trust;
use crate::update;
use std::fs;
use std::path::Path;

#[derive(Debug, PartialEq)]
pub enum State {
    Running,
    /// Claude runs, but every conversation was closed or archived.
    NoConversation,
    HandingOff,
    Off,
    /// Its session is still closing.
    TurningOff,
    NeedsTrust,
    /// Axon keeps trying to start it.
    Failing,
    Starting,
    /// Axon itself isn't running.
    Stopped,
}

impl State {
    fn of(paths: &Paths, project: &Project, is_off: bool, axon_runs: bool) -> Self {
        let dir = &project.dir;
        let is_served = process::is_served(dir);
        if is_off && !is_served {
            State::Off
        } else if handoff::is_under_way(dir) {
            State::HandingOff
        } else if is_off && axon_runs {
            State::TurningOff
        } else if is_served && link::all_closed(dir) {
            State::NoConversation
        } else if is_served {
            State::Running
        } else if !trust::is_trusted(&paths.claude_json(), dir).unwrap_or(true) {
            State::NeedsTrust
        } else if !axon_runs {
            State::Stopped
        } else if records::failure(dir).exists() {
            State::Failing
        } else {
            State::Starting
        }
    }

    fn label(&self) -> &'static str {
        match self {
            State::Running => "running",
            State::NoConversation => "no conversation",
            State::HandingOff => "handing off",
            State::Off => "off",
            State::TurningOff => "turning off",
            State::NeedsTrust => "needs trust",
            State::Failing => "failing",
            State::Starting => "starting",
            State::Stopped => "not running",
        }
    }

    /// The command that helps, if there's something to do.
    fn fix(&self, name: &str) -> Option<String> {
        Some(match self {
            State::NeedsTrust if name == MANAGER => "axon manager on".into(),
            State::NeedsTrust => format!("axon trust {name}"),
            State::Off => format!("axon on {name}"),
            State::Failing => format!("axon logs {name}"),
            State::NoConversation => format!("axon restart {name}"),
            State::Stopped => "axon start".into(),
            State::Running | State::HandingOff | State::Starting | State::TurningOff => {
                return None;
            }
        })
    }
}

/// Plain `axon`.
pub fn home(paths: &Paths) -> Result<(), String> {
    all(paths)?;
    // Suggest adding the folder the user is in. Without any projects, the list
    // already does.
    if prompt::is_person_there()
        && !project::names(paths).is_empty()
        && projects_here(paths).is_ok_and(|names| names.is_empty())
        && check_code_folders(paths, &["."]).is_ok()
    {
        println!("\nThis folder isn't a project yet. To add it: axon new");
    }
    Ok(())
}

/// The names of the projects that work in the current folder.
fn projects_here(paths: &Paths) -> Result<Vec<String>, String> {
    let here = std::env::current_dir().map_err(|e| e.to_string())?;
    let here = fs::canonicalize(here).map_err(|e| e.to_string())?;
    let projects = project::load_all(paths)?.projects.into_iter();
    Ok(projects
        .filter(|project| project.code_dirs.iter().any(|dir| here.starts_with(dir)))
        .map(|project| project.name)
        .collect())
}

pub fn all(paths: &Paths) -> Result<(), String> {
    let found = project::load_all(paths)?;
    let axon_runs = supervisor::lock(paths).is_err();
    if !axon_runs {
        println!("Axon isn't running. To start it: axon start");
    } else if service::is_running() {
        println!("Axon is running in the background");
    } else {
        println!("Axon is running in a terminal");
    }
    println!();

    let width = |texts: &mut dyn Iterator<Item = usize>| texts.max().unwrap_or(0) + 2;
    let names = width(&mut found.projects.iter().map(|p| p.name.chars().count()));
    let rows: Vec<(&Project, State)> = found
        .projects
        .iter()
        .map(|p| {
            let is_off = found.turned_off.contains(&p.name);
            (p, State::of(paths, p, is_off, axon_runs))
        })
        .collect();
    let states = width(&mut rows.iter().map(|(_, state)| state.label().len()));
    for (project, state) in &rows {
        // When nothing runs, the line at the top says what to do.
        let last = match state.fix(&project.name) {
            Some(fix) if *state != State::Stopped => format!("run: {fix}"),
            _ => folders(paths, project),
        };
        let row = format!("{:<names$}{:<states$}{last}", project.name, state.label());
        println!("{}", row.trim_end());
    }
    if rows.iter().all(|(project, _)| project.name == MANAGER) && found.problems.is_empty() {
        println!("No projects yet. To add one, go to its folder and run: axon new");
    }
    for problem in &found.problems {
        println!("! {problem}");
    }
    update::mention_new_version(paths);
    Ok(())
}

pub fn one(paths: &Paths, name: &str) -> Result<(), String> {
    let (project, state) = find(paths, name)?;
    println!("{name}: {}", state.label());
    if let Ok(reason) = fs::read_to_string(records::failure(&project.dir)) {
        println!("  problem   {}", reason.trim());
    }
    if let Some(fix) = state.fix(name) {
        println!("  to fix    {fix}");
    }
    if state == State::Running
        && let Some(link) = link::current(&project.dir)
    {
        println!("  open      {link}");
    }
    for dir in &project.code_dirs {
        println!("  code      {}", short(paths, dir));
    }
    println!("  settings  {}", short(paths, &project.dir));
    let journal = journal::last_lines(&project.dir, 1)?;
    if !journal.is_empty() {
        println!("  journal   {journal}");
    }
    Ok(())
}

/// Fails if the project has a problem that keeps Axon from reading it.
pub fn find(paths: &Paths, name: &str) -> Result<(Project, State), String> {
    if name != MANAGER {
        project::find_dir(paths, name)?;
    }
    let found = project::load_all(paths)?;
    let is_off = found.turned_off.iter().any(|off| off == name);
    let project = found.projects.into_iter().find(|p| p.name == name);
    let project = project.ok_or_else(|| {
        if name == MANAGER {
            return "the manager is off. To turn it on: axon manager on".to_string();
        }
        let start = format!("skipped {name}: ");
        let mut problems = found.problems.iter();
        let problem = problems.find_map(|problem| problem.strip_prefix(&start));
        format!("{name} has a problem: {}", problem.unwrap_or("unknown"))
    })?;
    let axon_runs = supervisor::lock(paths).is_err();
    let state = State::of(paths, &project, is_off, axon_runs);
    Ok((project, state))
}

/// For commands that need a running session.
pub fn why_not_running(paths: &Paths, name: &str) -> Result<String, String> {
    let (_, state) = find(paths, name)?;
    let fix = state.fix(name);
    let fix = fix.map_or(String::new(), |fix| format!(". To fix that: {fix}"));
    Ok(match state {
        State::Stopped => "Axon isn't running. To start it: axon start".into(),
        _ => format!("{name} is {}{fix}", state.label()),
    })
}

fn folders(paths: &Paths, project: &Project) -> String {
    let dirs = project.code_dirs.iter().map(|dir| short(paths, dir));
    dirs.collect::<Vec<_>>().join(", ")
}

/// Writes the home folder as `~`.
pub fn short(paths: &Paths, path: &Path) -> String {
    let real_home = fs::canonicalize(&paths.home).unwrap_or(paths.home.clone());
    for home in [&paths.home, &real_home] {
        if let Ok(rest) = path.strip_prefix(home) {
            return format!("~/{}", rest.display());
        }
    }
    path.display().to_string()
}
