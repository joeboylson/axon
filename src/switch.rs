//! `axon off` and `axon on`: stop a project's session and keep it off, or bring
//! it back. The running Axon sees the change within a few seconds.

use crate::paths::Paths;
use crate::project::{self, OFF_FILE};
use std::fs;
use std::io::ErrorKind;

pub fn off(paths: &Paths, name: &str) -> Result<(), String> {
    let file = project::find_dir(paths, name)?.join(OFF_FILE);
    let note = format!("This project is off. Turn it back on with `axon on {name}`.\n");
    fs::write(&file, note).map_err(|e| format!("can't write {}: {e}", file.display()))?;
    println!("✔ {name} is off, and stays off until you run `axon on {name}`");
    println!("  Its open conversations come back if you do that within about 4 hours.");
    Ok(())
}

pub fn on(paths: &Paths, name: &str) -> Result<(), String> {
    let file = project::find_dir(paths, name)?.join(OFF_FILE);
    match fs::remove_file(&file) {
        Err(e) if e.kind() != ErrorKind::NotFound => {
            Err(format!("can't delete {}: {e}", file.display()))
        }
        _ => {
            println!("✔ {name} is on");
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_and_on_change_only_the_named_project() {
        let home = std::env::temp_dir().join(format!("axon-switch-test-{}", std::process::id()));
        let paths = Paths::new(home.clone());
        fs::create_dir_all(home.join("code")).unwrap();
        for name in ["one", "two"] {
            let dir = paths.axon_dir.join(name);
            fs::create_dir_all(&dir).unwrap();
            let text = r#"{"folders": [{"path": "../../code"}]}"#;
            fs::write(dir.join(project::WORKSPACE_FILE), text).unwrap();
        }
        let states = || -> Vec<bool> {
            let found = project::load_all(&paths).unwrap();
            found.projects.iter().map(|p| p.off).collect()
        };

        off(&paths, "one").unwrap();
        off(&paths, "one").unwrap();
        assert_eq!(states(), [true, false]);
        on(&paths, "one").unwrap();
        on(&paths, "one").unwrap();
        assert_eq!(states(), [false, false]);
        assert!(off(&paths, "missing").is_err());

        fs::remove_dir_all(&home).unwrap();
    }
}
