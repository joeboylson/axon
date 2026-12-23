//! The Claude Code plugin. It's part of the program, so the two always match.
//! `axon install` writes it to a folder and tells Claude Code to use that.

use crate::command;
use crate::json_file;
use crate::paths::Paths;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

const FILES: [(&str, &str); 4] = [
    (
        ".claude-plugin/plugin.json",
        include_str!("../.claude-plugin/plugin.json"),
    ),
    (
        ".claude-plugin/marketplace.json",
        include_str!("../.claude-plugin/marketplace.json"),
    ),
    ("hooks/hooks.json", include_str!("../hooks/hooks.json")),
    (
        "skills/new-project/SKILL.md",
        include_str!("../skills/new-project/SKILL.md"),
    ),
];

pub fn install(paths: &Paths) -> Result<(), String> {
    let own = paths.plugin_dir();
    let current = current_source(paths);
    match &current {
        // For someone working on Axon, it's their copy of the repo.
        Some(folder) if *folder != own && folder.exists() => {
            println!("  using the plugin from {}", folder.display());
        }
        _ => write_files(&own)?,
    }
    if current.is_some_and(|folder| folder.exists()) {
        refresh()?;
    } else {
        let own = own.display().to_string();
        let add = ["claude", "plugin", "marketplace", "add", &own];
        if command::run(&add).is_err() {
            // Claude Code doesn't always swap one source for another.
            command::run(&["claude", "plugin", "marketplace", "remove", "axon"])?;
            command::run(&add)?;
        }
    }
    // `install` skips a plugin that's already there, and `update` refreshes it.
    command::run(&["claude", "plugin", "install", "axon@axon"])?;
    command::run(&["claude", "plugin", "update", "axon@axon"])
}

fn write_files(dir: &std::path::Path) -> Result<(), String> {
    let problem = |e: std::io::Error| format!("can't write {}: {e}", dir.display());
    // An older version may have had other files.
    if dir.exists() {
        fs::remove_dir_all(dir).map_err(problem)?;
    }
    for (name, text) in FILES {
        let file = dir.join(name);
        fs::create_dir_all(file.parent().unwrap_or(dir))
            .and_then(|_| fs::write(&file, text))
            .map_err(problem)?;
    }
    Ok(())
}

/// Has Claude Code read the plugin's folder again.
fn refresh() -> Result<(), String> {
    let output = Command::new("claude")
        .args(["plugin", "marketplace", "update", "axon"])
        .output()
        .map_err(|e| format!("can't run claude: {e}"))?;
    if output.status.success() {
        Ok(())
    } else {
        let text = [output.stdout, output.stderr].concat();
        Err(String::from_utf8_lossy(&text).trim().to_string())
    }
}

/// The folder Claude Code gets the plugin from, if it's a folder. Before 0.15,
/// it was GitHub.
fn current_source(paths: &Paths) -> Option<PathBuf> {
    let settings = json_file::read(&paths.user_settings()).ok()?;
    let source = &settings["extraKnownMarketplaces"]["axon"]["source"];
    source["path"].as_str().map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir::TestDir;
    use std::path::Path;

    fn count_files(dir: &Path) -> usize {
        let entries = fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().path());
        entries
            .map(|path| if path.is_dir() { count_files(&path) } else { 1 })
            .sum()
    }

    #[test]
    fn has_every_file_and_leaves_no_old_ones() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
        let folders = [".claude-plugin", "hooks", "skills"];
        let in_repo: usize = folders.iter().map(|f| count_files(&repo.join(f))).sum();
        assert_eq!(FILES.len(), in_repo, "a plugin file is missing in FILES");

        let home = TestDir::new("plugin");
        let dir = home.join("plugin");
        fs::create_dir_all(dir.join("skills/old")).unwrap();
        fs::write(dir.join("skills/old/SKILL.md"), "").unwrap();
        write_files(&dir).unwrap();
        assert_eq!(count_files(&dir), FILES.len());
        let skill = "skills/new-project/SKILL.md";
        let read = |dir: &Path| fs::read_to_string(dir.join(skill)).unwrap();
        assert_eq!(read(&dir), read(repo));
    }
}
