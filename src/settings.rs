//! The Claude Code settings Axon manages.

use crate::json_file;
use crate::project::Project;
use serde_json::Value;
use std::path::Path;

/// The rules `axon install` adds, as (list in `permissions`, rule). Claude
/// can't edit the files that decide what a session can do or that Axon keeps
/// for it. Commands that change those, or delete a project, need the user's OK.
pub const AXON_RULES: [(&str, &str); 11] = [
    ("allow", "Bash(axon journal *)"),
    ("deny", "Edit(~/.axon/*/axon.code-workspace)"),
    ("deny", "Edit(~/.axon/*/axon.settings.json)"),
    ("deny", "Edit(~/.axon/axon.settings.json)"),
    ("deny", "Edit(~/.axon/manager/**)"),
    ("deny", "Edit(~/.axon/*/journal.md)"),
    ("deny", "Edit(~/.axon/*/.state/**)"),
    ("ask", "Bash(axon add-folder *)"),
    ("ask", "Bash(axon new *)"),
    ("ask", "Bash(axon remove *)"),
    ("ask", "Bash(axon manager *)"),
];

/// Rules that earlier versions added and `axon install` takes out. This one let
/// a session change the `CLAUDE.md` of every other project without asking.
const OLD_RULES: [(&str, &str); 1] = [("allow", "Edit(~/.axon/**)")];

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

/// Adds `AXON_RULES` to the user's settings file, and removes `OLD_RULES`. Returns whether the file
/// changed.
pub fn add_axon_rules(user_settings: &Path) -> Result<bool, String> {
    json_file::edit(user_settings, |root| {
        let permissions = json_file::object(root, "permissions", user_settings)?;
        for (list, old) in OLD_RULES {
            if let Some(rules) = permissions.get_mut(list).and_then(Value::as_array_mut) {
                rules.retain(|rule| rule != old);
            }
        }
        for (list, rule) in AXON_RULES {
            let rules = permissions
                .entry(list)
                .or_insert_with(|| Value::Array(Vec::new()))
                .as_array_mut()
                .ok_or_else(|| {
                    format!(
                        "\"permissions.{list}\" in {} isn't a list",
                        user_settings.display()
                    )
                })?;
            let rule = Value::String(rule.into());
            if !rules.contains(&rule) {
                rules.push(rule);
            }
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir::TestDir;
    use std::fs;

    #[test]
    fn add_axon_rules_adds_each_rule_once_and_keeps_other_settings() {
        let dir = TestDir::new("settings");
        let path = dir.join("settings.json");
        fs::write(
            &path,
            r#"{"zebra": 1, "permissions": {"defaultMode": "auto", "allow": ["Edit(~/.axon/**)", "Bash(ls)"]}, "apple": 2}"#,
        )
        .unwrap();

        assert!(add_axon_rules(&path).unwrap());
        assert!(!add_axon_rules(&path).unwrap());

        let text = fs::read_to_string(&path).unwrap();
        let value: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            value["permissions"]["allow"],
            serde_json::json!(["Bash(ls)", "Bash(axon journal *)"])
        );
        assert_eq!(
            value["permissions"]["deny"],
            serde_json::json!([
                "Edit(~/.axon/*/axon.code-workspace)",
                "Edit(~/.axon/*/axon.settings.json)",
                "Edit(~/.axon/axon.settings.json)",
                "Edit(~/.axon/manager/**)",
                "Edit(~/.axon/*/journal.md)",
                "Edit(~/.axon/*/.state/**)"
            ])
        );
        assert_eq!(
            value["permissions"]["ask"],
            serde_json::json!([
                "Bash(axon add-folder *)",
                "Bash(axon new *)",
                "Bash(axon remove *)",
                "Bash(axon manager *)"
            ])
        );
        assert_eq!(value["permissions"]["defaultMode"], "auto");
        assert!(
            text.find("zebra").unwrap() < text.find("apple").unwrap(),
            "key order changed"
        );
    }
}
