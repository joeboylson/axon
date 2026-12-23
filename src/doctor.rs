//! `axon doctor`: looks for everything that can keep sessions from working, and
//! says how to fix it. Changes nothing.

use crate::claude;
use crate::json_file;
use crate::paths::Paths;
use crate::project;
use crate::records;
use crate::settings;
use crate::supervisor;
use crate::trust;
use std::fs;

pub fn run(paths: &Paths) -> Result<(), String> {
    let problems = find_problems(paths);
    for (problem, fix) in &problems {
        println!("✘ {problem}\n  to fix: {fix}");
    }
    match problems.len() {
        0 => {
            println!("✔ everything looks good");
            Ok(())
        }
        1 => Err("found 1 problem".into()),
        count => Err(format!("found {count} problems")),
    }
}

/// Each problem and its fix, the ones that affect everything first.
fn find_problems(paths: &Paths) -> Vec<(String, String)> {
    let mut problems = Vec::new();
    let mut add = |problem: &str, fix: &str| problems.push((problem.into(), fix.into()));

    if let Some(problem) = claude::sign_in().problem() {
        let (problem, fix) = problem.split_once(". ").unwrap_or((problem, ""));
        add(problem, fix);
    }
    if !paths.axon_dir.is_dir() {
        add("Axon isn't set up yet", "axon install");
        return problems;
    }
    let user_settings = json_file::read(&paths.user_settings());
    match &user_settings {
        Err(e) => add(e, "correct that file"),
        Ok(user_settings) => {
            if user_settings["enabledPlugins"]["axon@axon"] != true {
                let problem = "Axon's Claude plugin is off, so there's no journal and no handoffs";
                add(problem, "axon install");
            }
            if !settings::has_axon_rules(user_settings) {
                add("some of Axon's safety rules are missing", "axon install");
            }
        }
    }
    if supervisor::lock(paths).is_ok() {
        add("Axon isn't running", "axon start");
    }

    let found = match project::load_all(paths) {
        Ok(found) => found,
        Err(e) => {
            add(&e, "axon install");
            return problems;
        }
    };
    for problem in &found.problems {
        add(problem, "correct that file or folder");
    }
    for project in &found.projects {
        let name = &project.name;
        if found.turned_off.contains(name) {
            continue;
        }
        if !trust::is_trusted(&paths.claude_json(), &project.dir).unwrap_or(true) {
            let fix = match name.as_str() {
                project::MANAGER => "axon manager on".to_string(),
                _ => format!("axon trust {name}"),
            };
            add(&format!("Claude Code doesn't trust {name} yet"), &fix);
        } else if let Ok(reason) = fs::read_to_string(records::failure(&project.dir)) {
            let problem = format!("{name} doesn't start: {}", reason.trim());
            add(&problem, &format!("see why with `axon logs {name}`"));
        }
    }
    problems
}
