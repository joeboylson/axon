//! `axon add-folder`: gives an existing project more code folders. Claude can't
//! edit workspace files itself, and has to ask before it runs this.

use crate::json_file;
use crate::paths::Paths;
use crate::project::{WORKSPACE_FILE, check_code_folders};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

pub fn run(paths: &Paths, name: &str, folders: &[&str]) -> Result<(), String> {
    let added = add(paths, name, folders)?;
    if added.is_empty() {
        println!("✔ {name} already has every folder you gave");
        return Ok(());
    }
    for folder in added {
        println!("✔ added {folder} to {name}");
    }
    println!("Its session can use this the next time it starts.");
    println!("To restart every session now: systemctl --user restart axon");
    Ok(())
}

/// Returns the folders it added, leaving out any the project already had.
fn add(paths: &Paths, name: &str, folders: &[&str]) -> Result<Vec<String>, String> {
    // One plain folder name, so `../site` can't reach outside ~/.axon.
    if Path::new(name).file_name() != Some(name.as_ref()) {
        return Err(format!("\"{name}\" isn't a project name"));
    }
    let dir = paths.axon_dir.join(name);
    let file = dir.join(WORKSPACE_FILE);
    let text = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    // Saving would drop any comments, so leave a file that has them alone.
    if serde_json::from_str::<Value>(&text).is_err() {
        return Err(format!(
            "{} has comments or isn't plain JSON, so add the folder by hand",
            file.display()
        ));
    }
    let new_dirs = check_code_folders(paths, folders)?;

    let mut added = Vec::new();
    json_file::edit(&file, |root| {
        let list = root
            .get_mut("folders")
            .and_then(Value::as_array_mut)
            .ok_or_else(|| format!("{} has no \"folders\" list", file.display()))?;
        for new_dir in &new_dirs {
            let listed = list.iter().any(|f| {
                f["path"]
                    .as_str()
                    .and_then(|path| fs::canonicalize(dir.join(path)).ok())
                    .is_some_and(|path| path == *new_dir)
            });
            if !listed {
                let path = new_dir.display().to_string();
                list.push(json!({ "path": path }));
                added.push(path);
            }
        }
        Ok(())
    })?;
    Ok(added)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project;

    #[test]
    fn adds_each_folder_once_and_refuses_risky_ones() {
        let home = std::env::temp_dir().join(format!("axon-add-test-{}", std::process::id()));
        let paths = Paths::new(home.clone());
        let dir = paths.axon_dir.join("site");
        for folder in ["one", "two"] {
            fs::create_dir_all(home.join(folder)).unwrap();
        }
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join(WORKSPACE_FILE);
        fs::write(
            &file,
            r#"{"folders": [{"path": "../../one"}], "settings": {"a": 1}}"#,
        )
        .unwrap();
        let (one, two) = (home.join("one"), home.join("two"));
        let (one, two) = (one.to_str().unwrap(), two.to_str().unwrap());

        assert_eq!(add(&paths, "site", &[one, two, two]).unwrap().len(), 1);
        assert!(add(&paths, "site", &[two]).unwrap().is_empty());
        let found = project::load_all(&paths).unwrap();
        assert_eq!(found.projects[0].code_dirs.len(), 2);
        assert_eq!(json_file::read(&file).unwrap()["settings"]["a"], 1);

        for risky in [
            home.to_str().unwrap(),
            "/",
            paths.axon_dir.to_str().unwrap(),
            dir.to_str().unwrap(),
        ] {
            assert!(add(&paths, "site", &[risky]).is_err(), "allowed {risky}");
        }
        for name in ["../site", "..", "", "site/"] {
            assert!(add(&paths, name, &[two]).is_err(), "allowed {name}");
        }
        assert!(add(&paths, "missing", &[two]).is_err());

        let commented = "{\n  // mine\n  \"folders\": []\n}";
        fs::write(&file, commented).unwrap();
        assert!(add(&paths, "site", &[two]).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), commented);

        fs::remove_dir_all(&home).unwrap();
    }
}
