//! The manager: an optional session for managing Axon by chatting with Claude.
//! It has its own folder but no code folders, so it isn't a normal project.

use crate::json_file;
use crate::new::offer_trust;
use crate::paths::Paths;
use crate::project::{GlobalSettings, WORKSPACE_FILE};
use crate::service;
use crate::supervisor;
use crate::trust;
use serde_json::{Value, json};
use std::fs;

fn instructions() -> String {
    include_str!("../templates/manager-CLAUDE.md")
        .replace("{restart}", service::RESTART)
        .replace("{log}", service::LOG)
}

pub fn on(paths: &Paths) -> Result<(), String> {
    write_folder(paths)?;
    offer_trust(&paths.claude_json(), &paths.manager_dir())?;
    set_enabled(paths, true)?;
    if !trust::is_trusted(&paths.claude_json(), &paths.manager_dir())? {
        println!("The manager is on, but can't start until Claude Code trusts its folder.");
    } else if supervisor::lock(paths).is_ok() {
        println!("✔ the manager is on, and starts when Axon does. Axon isn't running now.");
        println!("  Run `axon`, or `axon install` to run it in the background.");
    } else {
        println!("✔ the manager is on. Look for the session named \"manager\" in Claude");
    }
    Ok(())
}

pub fn off(paths: &Paths) -> Result<(), String> {
    set_enabled(paths, false)?;
    println!("✔ the manager is off, and stays off until you run `axon manager on`");
    Ok(())
}

/// Brings the manager's files up to date with this version of Axon, if it's on.
pub fn refresh(paths: &Paths) -> Result<(), String> {
    if GlobalSettings::read(paths)?.manager_session_enabled {
        write_folder(paths)?;
    }
    Ok(())
}

/// Given to the manager each time its session starts. Claude reads `CLAUDE.md`
/// only once per conversation, so an open one would keep the instructions from
/// before an update.
pub fn current_instructions(paths: &Paths) -> String {
    format!(
        "Axon may have been updated since this conversation began. These are your current instructions, and they replace any earlier ones. You can read them again at any time in {}.\n\n{}",
        paths.manager_dir().join("CLAUDE.md").display(),
        instructions()
    )
}

fn write_folder(paths: &Paths) -> Result<(), String> {
    let dir = paths.manager_dir();
    if dir.join(WORKSPACE_FILE).exists() {
        return Err(format!(
            "{} is already a project. Rename its folder first, since the manager needs that name",
            dir.display()
        ));
    }
    let file = dir.join("CLAUDE.md");
    fs::create_dir_all(&dir)
        .and_then(|_| fs::write(&file, instructions()))
        .map_err(|e| format!("can't write {}: {e}", file.display()))?;

    // These are easy to undo, so the manager doesn't need to ask each time.
    let settings = dir.join(".claude/settings.json");
    json_file::edit(&settings, |root| {
        json_file::object(root, "permissions", &settings)?.insert(
            "allow".into(),
            json!([
                "Bash(axon list)",
                "Bash(axon journal)",
                "Bash(axon on *)",
                "Bash(axon off *)"
            ]),
        );
        Ok(())
    })?;
    Ok(())
}

fn set_enabled(paths: &Paths, enabled: bool) -> Result<(), String> {
    if GlobalSettings::read(paths)?.manager_session_enabled != enabled {
        json_file::edit(&paths.global_settings(), |root| {
            root.insert("managerSessionEnabled".into(), Value::Bool(enabled));
            Ok(())
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{self, find_dir};
    use crate::test_dir::TestDir;

    #[test]
    fn manager_follows_its_setting_and_is_not_a_project() {
        let home = TestDir::new("manager");
        let paths = Paths::new(home.to_path_buf());
        fs::create_dir_all(&paths.axon_dir).unwrap();
        let count = || project::load_all(&paths).unwrap().projects.len();

        assert_eq!(count(), 0);
        write_folder(&paths).unwrap();
        assert_eq!(count(), 0);
        set_enabled(&paths, true).unwrap();
        let found = project::load_all(&paths).unwrap();
        assert_eq!(found.projects[0].name, "manager");
        assert!(found.projects[0].code_dirs.is_empty());
        assert!(found.problems.is_empty());
        assert!(find_dir(&paths, "manager").is_err());

        set_enabled(&paths, false).unwrap();
        let found = project::load_all(&paths).unwrap();
        assert!(found.projects.is_empty());
        assert_eq!(found.turned_off, ["manager"]);

        // Claude Code cuts off longer text from a hook.
        assert!(current_instructions(&paths).len() < 10_000);
        assert!(!current_instructions(&paths).contains('{'), "left a gap");

        // Someone's own project with that name is left alone.
        fs::write(paths.manager_dir().join(WORKSPACE_FILE), "{}").unwrap();
        assert!(write_folder(&paths).is_err());
        assert!(find_dir(&paths, "manager").is_ok());
    }
}
