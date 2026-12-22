//! `axon new`: creates a project folder, then offers to mark it trusted.

use crate::paths::Paths;
use crate::project::{MANAGER, WORKSPACE_FILE, check_code_folders};
use crate::prompt::confirm;
use crate::trust;
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};

const CLAUDE_MD_TEMPLATE: &str = include_str!("../templates/project-CLAUDE.md");

pub fn run(paths: &Paths, name: &str, folders: &[&str]) -> Result<(), String> {
    let dir = create(paths, name, folders)?;
    println!("✔ created {}", dir.display());
    offer_trust(&paths.claude_json(), &dir)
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
    let code_dirs = check_code_folders(paths, folders)?;

    let dir = paths.axon_dir.join(name);
    if dir.exists() {
        return Err(format!("{} already exists", dir.display()));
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

/// Shows the one change it would make to `~/.claude.json`, and makes it only
/// if the user says yes.
pub fn offer_trust(claude_json: &Path, dir: &Path) -> Result<(), String> {
    let by_hand = format!(
        "run `claude` once in {} and accept the trust prompt",
        dir.display()
    );
    match trust::is_trusted(claude_json, dir) {
        Ok(true) => println!("✔ Claude Code already trusts it"),
        Ok(false) => {
            println!("\nClaude Code has to trust this folder before Axon can start it.");
            println!("Dry run: this would set, in {},", claude_json.display());
            println!(
                "  projects[\"{}\"].hasTrustDialogAccepted = true",
                dir.display()
            );
            if confirm("Make that change?") {
                trust::mark(claude_json, dir)?;
                println!("✔ marked it trusted");
            } else {
                println!("Left it alone. To trust it yourself, {by_hand}.");
            }
        }
        Err(e) => println!("\nCan't check trust ({e}). To trust it yourself, {by_hand}."),
    }
    Ok(())
}

/// The name becomes a folder and a session name, so keep it simple.
fn check_name(name: &str) -> Result<(), String> {
    let ok = !name.is_empty()
        && !name.starts_with(['.', '-'])
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    if ok {
        Ok(())
    } else {
        Err(format!(
            "\"{name}\" can only use letters, numbers, -, _ and ., and can't start with . or -"
        ))
    }
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    fs::write(path, text).map_err(|e| format!("can't write {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project;

    #[test]
    fn a_new_project_can_be_read_back() {
        let root = std::env::temp_dir().join(format!("axon-new-test-{}", std::process::id()));
        let paths = Paths::new(root.clone());
        let code = root.join("code");
        fs::create_dir_all(&code).unwrap();
        let folders = [code.to_str().unwrap()];

        create(&paths, "site", &folders).unwrap();
        let found = project::load_all(&paths).unwrap();
        assert!(found.problems.is_empty());
        assert_eq!(found.projects.len(), 1);
        assert_eq!(found.projects[0].name, "site");
        assert_eq!(
            found.projects[0].code_dirs,
            [fs::canonicalize(&code).unwrap()]
        );

        // A code folder on a drive that isn't connected stays in the list.
        fs::remove_dir_all(&code).unwrap();
        let found = project::load_all(&paths).unwrap();
        assert_eq!(found.problems.len(), 1);
        assert_eq!(found.projects[0].code_dirs.len(), 1);
        fs::create_dir_all(&code).unwrap();

        assert!(create(&paths, "site", &folders).is_err());
        assert!(create(&paths, "-x", &folders).is_err());

        fs::remove_dir_all(&root).unwrap();
    }
}
