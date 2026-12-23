//! `axon off` and `axon on`: stop a project's session and keep it off, or bring
//! it back. The running Axon sees the change within a few seconds.

use crate::handoff;
use crate::hook::{self, Request};
use crate::json_file;
use crate::list::{self, State};
use crate::new::{offer_trust, show_result};
use crate::paths::Paths;
use crate::process;
use crate::project::{self, SETTINGS_FILE, Settings, find_dir};
use crate::prompt::{confirm, is_person_there};
use crate::supervisor;
use crate::trust;
use serde_json::Value;
use std::fs;
use std::path::Path;

/// `handoff` is the user's choice, or nothing if they still have to be asked.
pub fn off(paths: &Paths, name: &str, handoff: Option<bool>) -> Result<(), String> {
    let dir = find_dir(paths, name)?;
    let is_open = Settings::read(&dir)?.session_enabled && process::is_served(&dir);
    let handoff = match handoff {
        Some(choice) => choice,
        None if !is_open => false,
        None => {
            println!("This closes {name}'s open conversations. Without a handoff note, they come");
            println!("back only if you turn it on again within about 4 hours.");
            confirm("Save a note first?", true).map_err(|_| {
                format!("nobody can answer that here, so {name} is still on. Say which: axon off {name} --handoff, or --no-handoff")
            })?
        }
    };
    if handoff {
        return off_after_handoff(paths, name);
    }
    // One that's still being written isn't wanted any more.
    handoff::cancel(&dir);
    set_enabled(&dir, false)?;
    println!("✔ {name} is off, and stays off. To turn it on: axon on {name}");
    if process::is_served(&dir) && supervisor::lock(paths).is_ok() {
        println!("  But Axon isn't running, so nothing closes the session that's open now.");
        println!("  Stop its `claude remote-control` yourself.");
    }
    Ok(())
}

/// The running Axon turns the project off once the handoff is done.
fn off_after_handoff(paths: &Paths, name: &str) -> Result<(), String> {
    let dir = find_dir(paths, name)?;
    Settings::read(&dir)?;
    if handoff::pickup_file(&dir).exists() {
        // The note is saved and the conversation is closed already.
        set_enabled(&dir, false)?;
        println!("✔ {name} just did a handoff, so it's off now");
    } else {
        // One that's still being written will do.
        if !hook::request_file(&dir, Request::Handoff).exists() {
            handoff::request(paths, name).map_err(|e| format!("{e}. {name} is still on"))?;
        }
        let file = handoff::off_file(&dir);
        fs::write(&file, "").map_err(|e| format!("can't write {}: {e}", file.display()))?;
        println!("✔ {name} is writing a handoff note, then turns off. That takes up to 5 minutes");
        println!("  If a session is too busy to write one, nothing is closed and {name} stays on.");
    }
    println!("  `axon on {name}` starts a new conversation that picks up from the note.");
    Ok(())
}

pub fn on(paths: &Paths, name: &str) -> Result<(), String> {
    let dir = find_dir(paths, name)?;
    set_enabled(&dir, true)?;
    let found = project::load_all(paths)?;
    if !found.projects.iter().any(|project| project.name == name) {
        println!("{name} is on, but can't start until its problem is fixed. To see it: axon list");
        return Ok(());
    }
    if !trust::is_trusted(&paths.claude_json(), &dir)? {
        // The manager runs this without asking, so don't take a piped-in yes.
        // Claude Code asks the user before it runs `axon trust`.
        if !is_person_there() {
            println!("{name} is on, but can't start until the user trusts its folder.");
            println!("To ask them: axon trust {name}");
            return Ok(());
        }
        offer_trust(paths, name, &dir)?;
    }
    show_result(paths, name, &dir)
}

/// Lets Claude Code work in a project's folder, after asking. A rule in the
/// user's settings has Claude Code ask them too, before any session runs this. So
/// the manager can pass on a yes, even from the user's phone.
pub fn trust_project(paths: &Paths, name: &str) -> Result<(), String> {
    let dir = find_dir(paths, name)?;
    if trust::is_trusted(&paths.claude_json(), &dir)? {
        println!("✔ Claude Code already trusts {name}");
        return Ok(());
    }
    offer_trust(paths, name, &dir)?;
    if !trust::is_trusted(&paths.claude_json(), &dir)? {
        return Err(format!("{name} still isn't trusted, so it can't start"));
    }
    println!("✔ Claude Code trusts {name}");
    match list::find(paths, name)? {
        (_, State::Off) => {
            println!("  It's off. To turn it on: axon on {name}");
            Ok(())
        }
        _ => show_result(paths, name, &dir),
    }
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
    use crate::test_dir::TestDir;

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
        off(&paths, "one", None).unwrap();
        assert_eq!(turned_off(), ["one", "manager"]);
        on(&paths, "one").unwrap();
        assert_eq!(turned_off(), ["manager"]);
        assert!(off(&paths, "missing", None).is_err());

        // A broken file or a misspelled setting is reported, not guessed at.
        for broken in [
            "{",
            r#"{"sesionEnabled": false}"#,
            r#"{"sessionEnabled": "no"}"#,
        ] {
            fs::write(&file, broken).unwrap();
            assert!(off(&paths, "one", None).is_err());
            assert_eq!(fs::read_to_string(&file).unwrap(), broken);
            assert_eq!(project::load_all(&paths).unwrap().problems.len(), 1);
        }
    }
}
