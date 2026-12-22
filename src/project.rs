use crate::paths::Paths;
use serde::Deserialize;
use std::fs;
use std::path::{Path, PathBuf};

pub const WORKSPACE_FILE: &str = "axon.code-workspace";
/// A project with this file in its folder is turned off.
pub const OFF_FILE: &str = "axon.off";

/// One folder in `~/.axon`. Its Claude session runs in `dir` and works in
/// `code_dirs`.
pub struct Project {
    pub name: String,
    /// The project's own folder, `~/.axon/<name>`.
    pub dir: PathBuf,
    /// Every workspace folder outside `~/.axon`, in workspace order.
    pub code_dirs: Vec<PathBuf>,
    /// Turned off with `axon off`, so it gets no session.
    pub off: bool,
}

#[derive(Deserialize)]
struct Workspace {
    folders: Vec<Folder>,
}

#[derive(Deserialize)]
struct Folder {
    path: PathBuf,
}

/// The folder of an existing project. It works for a project with a broken
/// workspace file too, so that can still be removed.
pub fn find_dir(paths: &Paths, name: &str) -> Result<PathBuf, String> {
    // One plain folder name, so `..` or `../site` can't reach outside ~/.axon.
    let is_plain = Path::new(name).file_name() == Some(name.as_ref());
    let dir = paths.axon_dir.join(name);
    if is_plain && dir.is_dir() {
        Ok(dir)
    } else {
        Err(format!(
            "there's no project called \"{name}\". See them all with `axon list`"
        ))
    }
}

/// Turns each folder into a full path. Refuses one that isn't a folder or that
/// would give a session far too much access.
pub fn check_code_folders(paths: &Paths, folders: &[&str]) -> Result<Vec<PathBuf>, String> {
    if folders.is_empty() {
        return Err("give at least one code folder".into());
    }
    folders
        .iter()
        .map(|folder| {
            let path = fs::canonicalize(folder).map_err(|e| format!("{folder}: {e}"))?;
            if !path.is_dir() {
                return Err(format!("{folder} isn't a folder"));
            }
            if covers_home(paths, &path) {
                return Err(format!(
                    "{folder} covers your whole home folder, so pick a folder inside it"
                ));
            }
            if path.starts_with(real_path(&paths.axon_dir)) {
                return Err(format!("{folder} is inside {}", paths.axon_dir.display()));
            }
            Ok(path)
        })
        .collect()
}

/// Whether `path` is the home folder or contains it.
fn covers_home(paths: &Paths, path: &Path) -> bool {
    real_path(&paths.home).starts_with(path)
}

fn real_path(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// What's in `~/.axon` right now.
pub struct Found {
    /// Sorted by name.
    pub projects: Vec<Project>,
    /// Each project or folder that was left out or is missing, and why.
    pub problems: Vec<String>,
}

/// Reads every project in `~/.axon`.
pub fn load_all(paths: &Paths) -> Result<Found, String> {
    let axon_dir = &paths.axon_dir;
    let entries =
        fs::read_dir(axon_dir).map_err(|e| format!("can't read {}: {e}", axon_dir.display()))?;

    let mut dirs: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| path.is_dir())
        .collect();
    dirs.sort();

    let mut projects = Vec::new();
    let mut problems = Vec::new();
    for dir in dirs {
        match load(paths, &dir, &mut problems) {
            Ok(project) => projects.push(project),
            Err(e) => problems.push(format!("skipped {e}")),
        }
    }
    Ok(Found { projects, problems })
}

/// Adds any missing code folder to `problems`, but keeps it in the list, since
/// it may be on a drive that isn't connected yet.
fn load(paths: &Paths, dir: &Path, problems: &mut Vec<String>) -> Result<Project, String> {
    let name = dir
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| format!("{}: folder name isn't valid text", dir.display()))?
        .to_string();

    let file = dir.join(WORKSPACE_FILE);
    let text = fs::read_to_string(&file)
        .map_err(|e| format!("{name}: can't read {WORKSPACE_FILE}: {e}"))?;
    let workspace: Workspace =
        json5::from_str(&text).map_err(|e| format!("{name}: can't parse {WORKSPACE_FILE}: {e}"))?;

    // Compare real paths. VS Code sometimes writes short ones like `../../code`.
    let axon_dir = &paths.axon_dir;
    let real_axon_dir = real_path(axon_dir);
    let mut code_dirs = Vec::new();
    for folder in workspace.folders {
        match fs::canonicalize(dir.join(&folder.path)) {
            // The project's own `axon config` folder, or something else in ~/.axon.
            Ok(path) if path.starts_with(&real_axon_dir) => {}
            // Check here too, since a script or an edit by hand skips the check
            // in `axon new` and `axon add-folder`.
            Ok(path) if covers_home(paths, &path) => problems.push(format!(
                "{name}: left out {}, which covers your whole home folder",
                folder.path.display()
            )),
            Ok(path) => code_dirs.push(path),
            // The old `axon config` folder of a project that was renamed.
            Err(_) if folder.path.starts_with(axon_dir) => {}
            Err(e) => {
                problems.push(format!(
                    "{name}: can't open code folder {}: {e}",
                    folder.path.display()
                ));
                code_dirs.push(dir.join(&folder.path));
            }
        }
    }
    if code_dirs.is_empty() {
        return Err(format!("{name}: no folder outside {}", axon_dir.display()));
    }

    Ok(Project {
        name,
        dir: dir.to_path_buf(),
        code_dirs,
        off: dir.join(OFF_FILE).exists(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_dir_stays_inside_axon_dir() {
        let home = std::env::temp_dir().join(format!("axon-find-test-{}", std::process::id()));
        let paths = Paths::new(home.clone());
        fs::create_dir_all(paths.axon_dir.join("site")).unwrap();
        fs::create_dir_all(home.join("code")).unwrap();

        assert!(find_dir(&paths, "site").is_ok());
        let code = home.join("code");
        for name in ["", ".", "..", "../code", "site/", "site/..", "missing"] {
            assert!(find_dir(&paths, name).is_err(), "allowed {name:?}");
        }
        assert!(find_dir(&paths, code.to_str().unwrap()).is_err());

        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn load_leaves_out_the_home_folder_and_old_config_folders() {
        let home = std::env::temp_dir().join(format!("axon-project-test-{}", std::process::id()));
        let paths = Paths::new(home.clone());
        let dir = paths.axon_dir.join("site");
        fs::create_dir_all(&dir).unwrap();
        fs::create_dir_all(home.join("code")).unwrap();
        let old = paths.axon_dir.join("oldname");
        fs::write(
            dir.join(WORKSPACE_FILE),
            serde_json::json!({"folders": [
                {"path": old}, {"path": home}, {"path": "/"}, {"path": "../../code"}
            ]})
            .to_string(),
        )
        .unwrap();

        let found = load_all(&paths).unwrap();
        assert_eq!(found.projects[0].code_dirs, [real_path(&home.join("code"))]);
        assert_eq!(found.problems.len(), 2);

        fs::remove_dir_all(&home).unwrap();
    }
}
