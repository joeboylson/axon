//! `axon new`: creates a project folder, then offers to mark it trusted.

use crate::paths::Paths;
use crate::project::WORKSPACE_FILE;
use crate::prompt::confirm;
use crate::trust;
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};

const CLAUDE_MD_TEMPLATE: &str = include_str!("../templates/project-CLAUDE.md");

pub fn run(paths: &Paths, name: &str, folders: &[String]) -> Result<(), String> {
    let dir = create(&paths.axon_dir, name, folders)?;
    println!("✔ created {}", dir.display());
    offer_trust(&paths.claude_json(), &dir)
}

/// Creates `~/.axon/<name>` with its workspace file and `CLAUDE.md`.
/// Returns the new project folder.
fn create(axon_dir: &Path, name: &str, folders: &[String]) -> Result<PathBuf, String> {
    check_name(name)?;
    if folders.is_empty() {
        return Err("give at least one code folder".into());
    }

    // Full paths only, so turn `.` or `../site` into a real path now.
    let code_dirs = folders
        .iter()
        .map(|f| {
            let path = fs::canonicalize(f).map_err(|e| format!("{f}: {e}"))?;
            if !path.is_dir() {
                return Err(format!("{f} isn't a folder"));
            }
            if path.starts_with(axon_dir) {
                return Err(format!("{f} is inside {}", axon_dir.display()));
            }
            Ok(path)
        })
        .collect::<Result<Vec<_>, String>>()?;

    let dir = axon_dir.join(name);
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
fn offer_trust(claude_json: &Path, dir: &Path) -> Result<(), String> {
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
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    if ok {
        Ok(())
    } else {
        Err(format!(
            "\"{name}\" can only use letters, numbers, -, _ and ., and can't start with ."
        ))
    }
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    fs::write(path, text).map_err(|e| format!("can't write {}: {e}", path.display()))
}
