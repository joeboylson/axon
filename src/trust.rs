//! Claude Code won't start a session in a folder until someone accepts its
//! trust prompt, and it saves that answer per folder in `~/.claude.json`.
//! Axon sessions have no screen to show the prompt on, so `axon new` can mark
//! the new project trusted itself, after asking.

use crate::json_file;
use serde_json::Value;
use std::path::Path;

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
    match projects.get(&key(dir)) {
        None => Ok(false),
        Some(Value::Object(project)) => Ok(project.get(KEY) == Some(&Value::Bool(true))),
        Some(_) => Err(format!(
            "the entry for {} in {} isn't an object",
            dir.display(),
            claude_json.display()
        )),
    }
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

fn key(dir: &Path) -> String {
    dir.display().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn mark_trusts_only_the_one_folder() {
        let dir = std::env::temp_dir().join(format!("axon-trust-test-{}", std::process::id()));
        let claude_json = dir.join(".claude.json");
        fs::create_dir_all(&dir).unwrap();
        let other =
            r#"{"zebra": 1, "projects": {"/other": {"hasTrustDialogAccepted": false, "x": 1}}}"#;
        fs::write(&claude_json, other).unwrap();
        let project = Path::new("/home/you/.axon/site");

        assert!(!is_trusted(&claude_json, project).unwrap());
        mark(&claude_json, project).unwrap();
        assert!(is_trusted(&claude_json, project).unwrap());

        let value: Value =
            serde_json::from_str(&fs::read_to_string(&claude_json).unwrap()).unwrap();
        assert_eq!(
            value["projects"]["/other"],
            serde_json::json!({"hasTrustDialogAccepted": false, "x": 1})
        );
        assert_eq!(value["zebra"], 1);

        fs::remove_dir_all(&dir).unwrap();
    }
}
