//! `axon new`: creates a project folder, then offers to mark it trusted.

use crate::link;
use crate::list::short;
use crate::machine;
use crate::paths::Paths;
use crate::process;
use crate::project::{MANAGER, WORKSPACE_FILE, check_code_folders};
use crate::prompt::{self, NobodyThere, confirm};
use crate::supervisor::{self, session_name};
use crate::trust;
use serde_json::json;
use std::fs;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::{Duration, Instant};

const CLAUDE_MD_TEMPLATE: &str = include_str!("../templates/project-CLAUDE.md");

/// How long to wait for a session before saying where it is.
const LONGEST_WAIT: Duration = Duration::from_secs(20);

/// `name` and `folders` can both be left out. A lone folder is fine too, as in
/// `axon new ~/code/site`.
pub fn run(paths: &Paths, args: &[&str]) -> Result<(), String> {
    let (name, folders) = match args {
        [] => (None, vec!["."]),
        [first, rest @ ..] if first.contains('/') || *first == "." => {
            (None, [&[*first], rest].concat())
        }
        [name] => (Some(*name), vec!["."]),
        [name, folders @ ..] => (Some(*name), folders.to_vec()),
    };
    let dirs = check_code_folders(paths, &folders)?;
    if folders == ["."] {
        println!("Folder: {}", short(paths, &dirs[0]));
    }
    let name = match name {
        Some(name) => name.to_string(),
        None => {
            let suggestion = suggest_name(&dirs[0]);
            prompt::text("Project name?", &suggestion)
        }
    };
    let dir = create(paths, &name, &folders)?;
    println!("✔ created {name}");
    offer_trust(paths, &name, &dir)?;
    show_result(paths, &name, &dir)
}

/// The folder's name, with only what a project name can have.
fn suggest_name(folder: &Path) -> String {
    let name = folder.file_name().unwrap_or_default().to_string_lossy();
    let name = name.replace(|c: char| !is_allowed(c), "-");
    match name.trim_matches(['-', '.']) {
        "" => "project".into(),
        name => name.into(),
    }
}

/// Says whether the project's session is there, and where to find it.
pub fn show_result(paths: &Paths, name: &str, dir: &Path) -> Result<(), String> {
    if !trust::is_trusted(&paths.claude_json(), dir).unwrap_or(true) {
        println!(
            "{name} can't start until you say yes to that. To be asked again: axon trust {name}"
        );
        return Ok(());
    }
    if supervisor::lock(paths).is_ok() {
        println!("✔ {name} is on, but Axon isn't running. To start it: axon start");
        return Ok(());
    }
    // Scripts, and Claude, don't need to wait for the link.
    let start = Instant::now();
    while std::io::stdout().is_terminal() && start.elapsed() < LONGEST_WAIT {
        if let Some(link) = link::current(dir).filter(|_| process::is_served(dir)) {
            let machine = machine::name(&paths.machine_name()).unwrap_or_default();
            println!("✔ {name} is running");
            println!("  Open it:       {link}");
            println!("  On your phone: \"{}\"", session_name(&machine, name));
            return Ok(());
        }
        sleep(Duration::from_millis(500));
    }
    println!("✔ {name} is on. To see how it's doing: axon list {name}");
    Ok(())
}

/// Creates `~/.axon/<name>` with its workspace file and `CLAUDE.md`.
/// Returns the new project folder.
fn create(paths: &Paths, name: &str, folders: &[&str]) -> Result<PathBuf, String> {
    check_name(name)?;
    if name == "ask" {
        return Err("`axon journal ask` already means something else, so pick another name".into());
    }
    if name == MANAGER {
        return Err("Axon keeps that name for its manager session, so pick another".into());
    }
    let mut code_dirs = Vec::new();
    for dir in check_code_folders(paths, folders)? {
        if !code_dirs.contains(&dir) {
            code_dirs.push(dir);
        }
    }

    let dir = paths.axon_dir.join(name);
    if dir.exists() {
        return Err(format!(
            "you already have a project called {name}. To see it: axon list {name}"
        ));
    }

    let mut folders = vec![json!({ "name": "axon config", "path": dir.display().to_string() })];
    folders.extend(
        code_dirs
            .iter()
            .map(|d| json!({ "path": d.display().to_string() })),
    );
    let workspace = json!({ "folders": folders, "settings": {} });

    fs::create_dir_all(&dir).map_err(|e| format!("can't create {}: {e}", dir.display()))?;
    write(
        &dir.join(WORKSPACE_FILE),
        &(serde_json::to_string_pretty(&workspace).unwrap() + "\n"),
    )?;
    write(
        &dir.join("CLAUDE.md"),
        &CLAUDE_MD_TEMPLATE.replace("{name}", name),
    )?;
    Ok(dir)
}

/// Asks whether Claude Code may trust the project's folder, if it doesn't yet.
/// There's no option that says yes: that has to come from a person.
pub fn offer_trust(paths: &Paths, name: &str, dir: &Path) -> Result<(), String> {
    let claude_json = paths.claude_json();
    let by_hand = format!(
        "run `claude` once in {} and say yes there",
        short(paths, dir)
    );
    match trust::is_trusted(&claude_json, dir) {
        Ok(true) => return Ok(()),
        Ok(false) => {}
        Err(e) => {
            println!(
                "Can't tell whether Claude Code trusts {name}: {e}\nIf it doesn't, {by_hand}."
            );
            return Ok(());
        }
    }
    println!("\nClaude Code only works in folders you trust. This lets it start in {name}'s own");
    println!(
        "folder, {}, and work in the project's code folders.",
        short(paths, dir)
    );
    println!("Axon saves your answer in {}.", short(paths, &claude_json));
    match confirm("Trust it?", false) {
        Ok(true) => trust::mark(&claude_json, dir)?,
        Ok(false) => {}
        Err(NobodyThere) => {
            println!("That needs an answer from the user, and nobody can give one here.")
        }
    }
    Ok(())
}

/// The name becomes a folder and a session name, so keep it simple.
fn check_name(name: &str) -> Result<(), String> {
    let ok = !name.is_empty() && !name.starts_with(['.', '-']) && name.chars().all(is_allowed);
    if ok {
        Ok(())
    } else {
        Err(format!(
            "\"{name}\" can only use letters, numbers, -, _ and ., and can't start with . or -"
        ))
    }
}

fn is_allowed(c: char) -> bool {
    c.is_ascii_alphanumeric() || "-_.".contains(c)
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    fs::write(path, text).map_err(|e| format!("can't write {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project;
    use crate::test_dir::TestDir;

    #[test]
    fn a_new_project_can_be_read_back() {
        let root = TestDir::new("new");
        let paths = Paths::new(root.to_path_buf());
        let code = root.join("code");
        fs::create_dir_all(&code).unwrap();
        let folders = [code.to_str().unwrap(); 2];

        create(&paths, "site", &folders).unwrap();
        let found = project::load_all(&paths).unwrap();
        assert!(found.problems.is_empty());
        assert_eq!(found.projects.len(), 1);
        assert_eq!(found.projects[0].name, "site");
        assert_eq!(
            found.projects[0].code_dirs,
            [fs::canonicalize(&code).unwrap()]
        );

        let dir = paths.axon_dir.join("site");
        let text = fs::read_to_string(dir.join(WORKSPACE_FILE)).unwrap();
        let workspace: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            workspace["folders"][0],
            json!({"name": "axon config", "path": dir})
        );

        // A code folder on a drive that isn't connected stays in the list.
        fs::remove_dir_all(&code).unwrap();
        let found = project::load_all(&paths).unwrap();
        assert_eq!(found.problems.len(), 1);
        assert_eq!(found.projects[0].code_dirs.len(), 1);
        fs::create_dir_all(&code).unwrap();

        assert!(create(&paths, "site", &folders).is_err());
        assert!(create(&paths, "-x", &folders).is_err());
    }

    #[test]
    fn suggests_names_that_are_allowed() {
        for (folder, name) in [
            ("/code/site", "site"),
            ("/code/My Site (old)", "My-Site--old"),
            ("/code/.dotfiles", "dotfiles"),
            ("/", "project"),
        ] {
            assert_eq!(suggest_name(Path::new(folder)), name);
            check_name(name).unwrap();
        }
    }
}
