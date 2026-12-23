//! Reads the projects in `~/.axon`, and their settings.

use crate::cli;
use crate::json_file;
use crate::nightly;
use crate::paths::Paths;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use std::fs;
use std::path::{Path, PathBuf};

pub const WORKSPACE_FILE: &str = "axon.code-workspace";
/// Axon's settings, for one project or for all of Axon. The file is optional.
pub const SETTINGS_FILE: &str = "axon.settings.json";
/// The manager's folder and session name. See `manager.rs`.
pub const MANAGER: &str = "manager";
/// Set in every project session Axon starts, to the project's name.
pub const PROJECT_VARIABLE: &str = "AXON_PROJECT";
/// Set only in the manager's session.
pub const MANAGER_VARIABLE: &str = "AXON_MANAGER";

/// One folder in `~/.axon`. Its Claude session runs in `dir` and works in
/// `code_dirs`.
pub struct Project {
    pub name: String,
    /// The project's own folder, `~/.axon/<name>`.
    pub dir: PathBuf,
    /// Every workspace folder outside `~/.axon`, in workspace order.
    pub code_dirs: Vec<PathBuf>,
}

/// What a project's `axon.settings.json` can hold. Anything else in it is an
/// error, so a misspelled setting gets noticed.
#[derive(Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct Settings {
    /// Whether Axon keeps a session running for the project.
    pub session_enabled: bool,
    /// Claude has to add a journal line at least this often while it works.
    /// 0 turns that off.
    pub journal_every_minutes: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            session_enabled: true,
            journal_every_minutes: 30,
        }
    }
}

impl Settings {
    /// Reads a project's settings, or the defaults if it has no file.
    pub fn read(dir: &Path) -> Result<Self, String> {
        read_settings(&dir.join(SETTINGS_FILE))
    }
}

/// What `~/.axon/axon.settings.json` can hold.
#[derive(Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct GlobalSettings {
    /// Whether Axon keeps the manager session running.
    pub manager_session_enabled: bool,
    /// Whether projects get a handoff and a fresh session every night.
    pub nightly_restart_enabled: bool,
    /// When, in local time, like `03:00`.
    pub nightly_restart_time: String,
}

impl Default for GlobalSettings {
    fn default() -> Self {
        GlobalSettings {
            manager_session_enabled: false,
            nightly_restart_enabled: false,
            nightly_restart_time: "03:00".into(),
        }
    }
}

impl GlobalSettings {
    pub fn read(paths: &Paths) -> Result<Self, String> {
        let file = paths.global_settings();
        let settings: Self = read_settings(&file)?;
        nightly::parse_time(&settings.nightly_restart_time)
            .map_err(|e| format!("{}: {e}", file.display()))?;
        Ok(settings)
    }
}

fn read_settings<T: DeserializeOwned>(file: &Path) -> Result<T, String> {
    serde_json::from_value(json_file::read(file)?).map_err(|e| format!("{}: {e}", file.display()))
}

#[derive(Deserialize)]
struct Workspace {
    folders: Vec<Folder>,
}

#[derive(Deserialize)]
struct Folder {
    path: PathBuf,
}

/// Whether `dir` is the manager's folder, and not a project with the same name.
fn is_manager(dir: &Path) -> bool {
    dir.file_name().is_some_and(|name| name == MANAGER) && !dir.join(WORKSPACE_FILE).exists()
}

/// The folder of an existing project. It works for a project with a broken
/// workspace file too, so that can still be removed.
pub fn find_dir(paths: &Paths, name: &str) -> Result<PathBuf, String> {
    if is_manager(&paths.axon_dir.join(name)) {
        return Err("the manager isn't a normal project. Use `axon manager on` or `off`".into());
    }
    // One plain folder name, so `..` or `../site` can't reach outside ~/.axon.
    let is_plain = Path::new(name).file_name() == Some(name.as_ref());
    let dir = paths.axon_dir.join(name);
    if is_plain && dir.is_dir() {
        return Ok(dir);
    }
    let known = names(paths);
    let hint = match cli::closest(name, known.iter().map(String::as_str)) {
        Some(guess) => format!("Did you mean \"{guess}\"?"),
        None => known_names(paths),
    };
    Err(format!("there's no project called \"{name}\". {hint}"))
}

/// Every project's name, broken ones included, but not the manager.
pub fn names(paths: &Paths) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(&paths.axon_dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.path().is_dir() && !is_manager(&entry.path()))
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    names.sort();
    names
}

/// A sentence that lists them, for error messages.
pub fn known_names(paths: &Paths) -> String {
    match names(paths) {
        names if names.is_empty() => "There are none yet. To add one: axon new".into(),
        names => format!("You have: {}", names.join(", ")),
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
    /// Sorted by name, then the manager if it's on.
    pub projects: Vec<Project>,
    /// Names of the projects that shouldn't have a session, including any whose
    /// workspace file can't be read.
    pub turned_off: Vec<String>,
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
        .filter(|path| path.is_dir() && !is_manager(path))
        .collect();
    dirs.sort();

    let mut projects = Vec::new();
    let mut problems = Vec::new();
    let mut turned_off = Vec::new();
    for dir in dirs {
        let name = dir.file_name().unwrap_or_default().to_string_lossy();
        match Settings::read(&dir) {
            Ok(settings) if settings.session_enabled => {}
            Ok(_) => turned_off.push(name.into_owned()),
            Err(e) => {
                problems.push(format!("skipped {name}: {e}"));
                continue;
            }
        }
        match load(paths, &dir, &mut problems) {
            Ok(project) => projects.push(project),
            Err(e) => problems.push(format!("skipped {e}")),
        }
    }

    let manager_dir = paths.manager_dir();
    match GlobalSettings::read(paths) {
        Ok(settings) if !settings.manager_session_enabled => {
            // Don't switch off a project that has the same name.
            if is_manager(&manager_dir) {
                turned_off.push(MANAGER.into());
            }
        }
        Ok(_) if is_manager(&manager_dir) && manager_dir.is_dir() => projects.push(Project {
            name: MANAGER.into(),
            dir: manager_dir,
            code_dirs: Vec::new(),
        }),
        Ok(_) => problems.push(format!(
            "{} isn't set up for the manager. Run `axon manager on`",
            manager_dir.display()
        )),
        Err(e) => problems.push(e),
    }
    Ok(Found {
        projects,
        turned_off,
        problems,
    })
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
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir::TestDir;

    #[test]
    fn find_dir_stays_inside_axon_dir() {
        let home = TestDir::new("find");
        let paths = Paths::new(home.to_path_buf());
        fs::create_dir_all(paths.axon_dir.join("site")).unwrap();
        fs::create_dir_all(home.join("code")).unwrap();

        assert!(find_dir(&paths, "site").is_ok());
        let code = home.join("code");
        for name in ["", ".", "..", "../code", "site/", "site/..", "missing"] {
            assert!(find_dir(&paths, name).is_err(), "allowed {name:?}");
        }
        assert!(find_dir(&paths, code.to_str().unwrap()).is_err());
    }

    #[test]
    fn load_leaves_out_the_home_folder_and_old_config_folders() {
        let home = TestDir::new("project");
        let paths = Paths::new(home.to_path_buf());
        let dir = paths.axon_dir.join("site");
        fs::create_dir_all(&dir).unwrap();
        fs::create_dir_all(home.join("code")).unwrap();
        let old = paths.axon_dir.join("oldname");
        fs::write(
            dir.join(WORKSPACE_FILE),
            serde_json::json!({"folders": [
                {"path": old}, {"path": home.to_path_buf()}, {"path": "/"}, {"path": "../../code"}
            ]})
            .to_string(),
        )
        .unwrap();

        let found = load_all(&paths).unwrap();
        assert_eq!(found.projects[0].code_dirs, [real_path(&home.join("code"))]);
        assert_eq!(found.problems.len(), 2);
    }
}
