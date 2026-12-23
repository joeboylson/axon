//! Claude Code won't start a session in a folder until someone accepts its
//! trust prompt, and it saves that answer per folder in `~/.claude.json`.
//! Axon sessions have no screen to show the prompt on, so `axon new` and
//! `axon manager on` can mark the folder trusted themselves, after asking.

use crate::json_file;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

const KEY: &str = "hasTrustDialogAccepted";

/// Dry run: returns whether `dir` is already trusted. Fails if the file can't
/// be read or isn't laid out as expected, so `mark` is never asked to change a
/// file it doesn't understand.
pub fn is_trusted(claude_json: &Path, dir: &Path) -> Result<bool, String> {
    let config = json_file::read(claude_json)?;
    let projects = match config.get("projects") {
        None => return Ok(false),
        Some(Value::Object(projects)) => projects,
        Some(_) => {
            return Err(format!(
                "\"projects\" in {} isn't an object",
                claude_json.display()
            ));
        }
    };
    // Trusting a folder also covers the ones inside it.
    for folder in real_path(dir).ancestors() {
        match projects.get(&folder.display().to_string()) {
            None => {}
            Some(Value::Object(project)) => {
                if project.get(KEY) == Some(&Value::Bool(true)) {
                    return Ok(true);
                }
            }
            Some(_) => {
                return Err(format!(
                    "the entry for {} in {} isn't an object",
                    folder.display(),
                    claude_json.display()
                ));
            }
        }
    }
    Ok(false)
}

/// Sets `projects["<dir>"].hasTrustDialogAccepted` to true, and changes
/// nothing else.
pub fn mark(claude_json: &Path, dir: &Path) -> Result<(), String> {
    json_file::edit(claude_json, |root| {
        let projects = json_file::object(root, "projects", claude_json)?;
        json_file::object(projects, &key(dir), claude_json)?.insert(KEY.into(), Value::Bool(true));
        Ok(())
    })?;
    Ok(())
}

/// What Claude Code calls `dir`. It uses the real path, even if this one goes
/// through a link.
pub fn key(dir: &Path) -> String {
    real_path(dir).display().to_string()
}

fn real_path(dir: &Path) -> PathBuf {
    fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir::TestDir;

    #[test]
    fn mark_trusts_only_the_one_folder() {
        let dir = TestDir::new("trust");
        let claude_json = dir.join(".claude.json");
        let other =
            r#"{"zebra": 1, "projects": {"/other": {"hasTrustDialogAccepted": false, "x": 1}}}"#;
        fs::write(&claude_json, other).unwrap();
        let project = Path::new("/home/you/.axon/site");

        assert!(!is_trusted(&claude_json, project).unwrap());
        mark(&claude_json, project).unwrap();
        assert!(is_trusted(&claude_json, project).unwrap());
        assert!(is_trusted(&claude_json, &project.join("inside")).unwrap());
        assert!(!is_trusted(&claude_json, project.parent().unwrap()).unwrap());
        assert!(!is_trusted(&claude_json, Path::new("/home/you/.axon/site2")).unwrap());

        let value: Value =
            serde_json::from_str(&fs::read_to_string(&claude_json).unwrap()).unwrap();
        assert_eq!(
            value["projects"]["/other"],
            serde_json::json!({"hasTrustDialogAccepted": false, "x": 1})
        );
        assert_eq!(value["zebra"], 1);
    }

    #[test]
    fn a_linked_folder_goes_by_its_real_path() {
        let dir = TestDir::new("trust-real");
        let claude_json = dir.join(".claude.json");
        let (real, link) = (dir.join("real"), dir.join("link"));
        fs::create_dir_all(&real).unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        mark(&claude_json, &link).unwrap();
        assert!(is_trusted(&claude_json, &real).unwrap());
        assert!(is_trusted(&claude_json, &link).unwrap());
        assert!(
            !fs::read_to_string(&claude_json)
                .unwrap()
                .contains("/link\"")
        );
    }
}
