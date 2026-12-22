//! `axon off` and `axon on`: stop a project's session and keep it off, or bring
//! it back. The running Axon sees the change within a few seconds.

use crate::handoff;
use crate::json_file;
use crate::paths::Paths;
use crate::process;
use crate::project::{SETTINGS_FILE, Settings, find_dir};
use crate::prompt::confirm;
use serde_json::Value;
use std::path::Path;

pub fn off(paths: &Paths, name: &str) -> Result<(), String> {
    let dir = find_dir(paths, name)?;
    if Settings::read(&dir)?.session_enabled && process::is_served(&dir) {
        println!("This closes {name}'s open conversations.");
        println!("They come back only if you turn it on again within about 4 hours.");
        if confirm("Save a handoff first, so a later session knows where you stopped?") {
            return off_after_handoff(paths, name);
        }
    }
    // One that's still being written would hold this up.
    handoff::cancel(&dir);
    set_enabled(&dir, false)?;
    println!("✔ {name} is off, and stays off until you run `axon on {name}`");
    Ok(())
}

/// The running Axon lets the handoff finish before it stops the session.
pub fn off_after_handoff(paths: &Paths, name: &str) -> Result<(), String> {
    let dir = find_dir(paths, name)?;
    handoff::request(paths, name)?;
    set_enabled(&dir, false)?;
    println!("✔ {name} is writing a handoff note, then turns off. That takes up to 5 minutes");
    println!("  If a session is too busy to write one, nothing is closed and {name} stays on.");
    println!("  `axon on {name}` starts a new conversation that picks up from the note.");
    Ok(())
}

pub fn on(paths: &Paths, name: &str) -> Result<(), String> {
    set_enabled(&find_dir(paths, name)?, true)?;
    println!("✔ {name} is on");
    Ok(())
}

pub fn set_enabled(dir: &Path, enabled: bool) -> Result<(), String> {
    // Axon ignores a file it can't read, so don't claim a change to one worked.
    if Settings::read(dir)?.session_enabled != enabled {
        json_file::edit(&dir.join(SETTINGS_FILE), |root| {
            root.insert("sessionEnabled".into(), Value::Bool(enabled));
            Ok(())
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project;
    use crate::test_dir::TestDir;
    use std::fs;

    #[test]
    fn off_and_on_change_only_the_named_project() {
        let home = TestDir::new("switch");
        let paths = Paths::new(home.to_path_buf());
        fs::create_dir_all(home.join("code")).unwrap();
        for name in ["one", "two"] {
            let dir = paths.axon_dir.join(name);
            fs::create_dir_all(&dir).unwrap();
            let text = r#"{"folders": [{"path": "../../code"}]}"#;
            fs::write(dir.join(project::WORKSPACE_FILE), text).unwrap();
        }
        let turned_off = || project::load_all(&paths).unwrap().turned_off;
        let file = paths.axon_dir.join("one").join(SETTINGS_FILE);

        on(&paths, "one").unwrap();
        assert!(!file.exists(), "a project that's on needs no file");
        off(&paths, "one").unwrap();
        assert_eq!(turned_off(), ["one", "manager"]);
        on(&paths, "one").unwrap();
        assert_eq!(turned_off(), ["manager"]);
        assert!(off(&paths, "missing").is_err());

        // A broken file or a misspelled setting is reported, not guessed at.
        for broken in [
            "{",
            r#"{"sesionEnabled": false}"#,
            r#"{"sessionEnabled": "no"}"#,
        ] {
            fs::write(&file, broken).unwrap();
            assert!(off(&paths, "one").is_err());
            assert_eq!(fs::read_to_string(&file).unwrap(), broken);
            assert_eq!(project::load_all(&paths).unwrap().problems.len(), 1);
        }
    }
}
