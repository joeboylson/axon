//! The two Claude Code settings Axon manages.

use crate::json_file;
use crate::project::Project;
use serde_json::Value;
use std::path::Path;

/// The rule `axon setup` adds so every session can edit anything in ~/.axon
/// without asking.
pub const AXON_EDIT_RULE: &str = "Edit(~/.axon/**)";

/// Sets `permissions.additionalDirectories` in the project's
/// `.claude/settings.json` to its code folders, so the session can work in
/// them. Axon owns that one list; every other setting in the file is kept.
pub fn sync(project: &Project) -> Result<(), String> {
    let path = project.dir.join(".claude").join("settings.json");
    let dirs = project
        .code_dirs
        .iter()
        .map(|d| Value::String(d.display().to_string()))
        .collect();

    json_file::edit(&path, |root| {
        json_file::object(root, "permissions", &path)?
            .insert("additionalDirectories".into(), Value::Array(dirs));
        Ok(())
    })?;
    Ok(())
}

/// Adds `AXON_EDIT_RULE` to `permissions.allow` in the user's settings file.
/// Returns whether the file changed.
pub fn allow_axon_edits(user_settings: &Path) -> Result<bool, String> {
    json_file::edit(user_settings, |root| {
        let allow = json_file::object(root, "permissions", user_settings)?
            .entry("allow")
            .or_insert_with(|| Value::Array(Vec::new()))
            .as_array_mut()
            .ok_or_else(|| {
                format!(
                    "\"permissions.allow\" in {} isn't a list",
                    user_settings.display()
                )
            })?;
        let rule = Value::String(AXON_EDIT_RULE.into());
        if !allow.contains(&rule) {
            allow.push(rule);
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn allow_axon_edits_adds_the_rule_once_and_keeps_other_settings() {
        let dir = std::env::temp_dir().join(format!("axon-settings-test-{}", std::process::id()));
        let path = dir.join("settings.json");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            &path,
            r#"{"zebra": 1, "permissions": {"defaultMode": "auto"}, "apple": 2}"#,
        )
        .unwrap();

        assert!(allow_axon_edits(&path).unwrap());
        assert!(!allow_axon_edits(&path).unwrap());

        let text = fs::read_to_string(&path).unwrap();
        let value: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            value["permissions"]["allow"],
            serde_json::json!([AXON_EDIT_RULE])
        );
        assert_eq!(value["permissions"]["defaultMode"], "auto");
        assert!(
            text.find("zebra").unwrap() < text.find("apple").unwrap(),
            "key order changed"
        );

        fs::remove_dir_all(&dir).unwrap();
    }
}
