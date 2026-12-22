use serde::Deserialize;
use std::fs;
use std::path::{Path, PathBuf};

pub const WORKSPACE_FILE: &str = "axon.code-workspace";

/// One folder in `~/.axon`. Its Claude session runs in `dir` and works in
/// `code_dirs`.
pub struct Project {
    pub name: String,
    /// The project's own folder, `~/.axon/<name>`.
    pub dir: PathBuf,
    /// Every workspace folder outside `~/.axon`, in workspace order.
    pub code_dirs: Vec<PathBuf>,
}

#[derive(Deserialize)]
struct Workspace {
    folders: Vec<Folder>,
}

#[derive(Deserialize)]
struct Folder {
    path: PathBuf,
}

/// What's in `~/.axon` right now.
pub struct Found {
    /// Sorted by name.
    pub projects: Vec<Project>,
    /// Why each unreadable project was left out, so one bad file doesn't hide
    /// the rest.
    pub skipped: Vec<String>,
}

/// Reads every project in `axon_dir`.
pub fn load_all(axon_dir: &Path) -> Result<Found, String> {
    let entries =
        fs::read_dir(axon_dir).map_err(|e| format!("can't read {}: {e}", axon_dir.display()))?;

    let mut dirs: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| path.is_dir())
        .collect();
    dirs.sort();

    let mut projects = Vec::new();
    let mut skipped = Vec::new();
    for dir in dirs {
        match load(axon_dir, &dir) {
            Ok(project) => projects.push(project),
            Err(e) => skipped.push(format!("skipped {e}")),
        }
    }
    Ok(Found { projects, skipped })
}

fn load(axon_dir: &Path, dir: &Path) -> Result<Project, String> {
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

    // Skip the project's own `axon config` folder, and anything else in ~/.axon.
    let code_dirs: Vec<PathBuf> = workspace
        .folders
        .into_iter()
        .map(|f| f.path)
        .filter(|path| !path.starts_with(axon_dir))
        .collect();
    if code_dirs.is_empty() {
        return Err(format!("{name}: no folder outside {}", axon_dir.display()));
    }

    Ok(Project {
        name,
        dir: dir.to_path_buf(),
        code_dirs,
    })
}
