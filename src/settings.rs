//! The Claude Code settings Axon manages.

use crate::json_file;
use crate::project::{MANAGER, Project};
use serde_json::{Map, Value};
use std::path::Path;

/// The rules `axon install` adds, as (list in `permissions`, rule). Claude
/// can't edit the files that decide what a session can do or that Axon keeps
/// for it. Commands that change those, or delete a project, need the user's OK,
/// also when Claude runs them by their full path. These don't start with `*axon`,
/// because then a note that only mentions such a command would need an OK too.
pub const AXON_RULES: [(&str, &str); 35] = [
    ("allow", "Bash(axon journal *)"),
    ("allow", "Bash(axon handoff-save *)"),
    ("deny", "Edit(~/.axon/*/axon.code-workspace)"),
    ("deny", "Edit(~/.axon/*/axon.settings.json)"),
    ("deny", "Edit(~/.axon/axon.settings.json)"),
    ("deny", "Edit(~/.axon/manager/**)"),
    ("deny", "Edit(~/.axon/*/records/**)"),
    ("deny", "Edit(~/.local/share/axon/**)"),
    // Every session of the project follows these.
    ("ask", "Edit(~/.axon/*/CLAUDE.md)"),
    ("ask", "Edit(~/.axon/*/.claude/**)"),
    ("ask", "Bash(axon add-folder *)"),
    ("ask", "Bash(*/axon add-folder *)"),
    ("ask", "Bash(axon new *)"),
    ("ask", "Bash(*/axon new *)"),
    // `axon on` never grants trust for Claude, so this is the only way for one
    // that exists already.
    ("ask", "Bash(axon trust *)"),
    ("ask", "Bash(*/axon trust *)"),
    ("ask", "Bash(axon remove *)"),
    ("ask", "Bash(*/axon remove *)"),
    ("ask", "Bash(axon manager *)"),
    ("ask", "Bash(*/axon manager *)"),
    ("ask", "Bash(axon handoff *)"),
    ("ask", "Bash(*/axon handoff *)"),
    ("ask", "Bash(axon nightly *)"),
    ("ask", "Bash(*/axon nightly *)"),
    ("ask", "Bash(axon stop *)"),
    ("ask", "Bash(*/axon stop)"),
    ("ask", "Bash(*/axon stop *)"),
    ("ask", "Bash(axon restart *)"),
    ("ask", "Bash(*/axon restart)"),
    ("ask", "Bash(*/axon restart *)"),
    ("ask", "Bash(axon uninstall *)"),
    ("ask", "Bash(*/axon uninstall)"),
    ("ask", "Bash(*/axon uninstall *)"),
    // Or a session could stop itself from having to keep a journal.
    ("ask", "Bash(axon journal every *)"),
    ("ask", "Bash(*/axon journal every *)"),
];

/// Rules that earlier versions added and `axon install` takes out. The first one
/// let a session change the `CLAUDE.md` of every other project without asking.
const OLD_RULES: [(&str, &str); 3] = [
    ("allow", "Edit(~/.axon/**)"),
    ("deny", "Edit(~/.axon/*/journal.md)"),
    ("deny", "Edit(~/.axon/*/.state/**)"),
];

/// Rules for project sessions, so one can't close another without the user's OK.
/// The manager may do that by itself, so these can't be in the user's settings.
const PROJECT_RULES: [(&str, &str); 2] =
    [("ask", "Bash(axon off *)"), ("ask", "Bash(*/axon off *)")];

/// Sets `permissions.additionalDirectories` in the project's
/// `.claude/settings.json` to its code folders, so the session can work in
/// them. Also adds `PROJECT_RULES`. Axon owns that one list; every other setting
/// in the file is kept.
pub fn sync(project: &Project) -> Result<(), String> {
    let path = project.dir.join(".claude").join("settings.json");
    let dirs: Vec<Value> = project
        .code_dirs
        .iter()
        .map(|d| Value::String(d.display().to_string()))
        .collect();

    json_file::edit(&path, |root| {
        json_file::object(root, "permissions", &path)?
            .insert("additionalDirectories".into(), Value::Array(dirs.clone()));
        if project.name != MANAGER {
            add_rules(root, &PROJECT_RULES, &path)?;
        }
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
        add_rules(root, &AXON_RULES, user_settings)
    })
}

pub fn has_axon_rules(user_settings: &Value) -> bool {
    AXON_RULES.iter().all(|(list, rule)| {
        let rules = user_settings["permissions"][list].as_array();
        rules.is_some_and(|rules| rules.iter().any(|known| known == rule))
    })
}

/// Takes out everything `axon install` ever added.
pub fn remove_axon_rules(user_settings: &Path) -> Result<bool, String> {
    json_file::edit(user_settings, |root| {
        let Some(permissions) = root.get_mut("permissions").and_then(Value::as_object_mut) else {
            return Ok(());
        };
        for (list, old) in AXON_RULES.iter().chain(&OLD_RULES) {
            if let Some(rules) = permissions.get_mut(*list).and_then(Value::as_array_mut) {
                rules.retain(|rule| rule != old);
            }
        }
        Ok(())
    })
}

/// Adds each rule that isn't there yet.
fn add_rules(
    root: &mut Map<String, Value>,
    new_rules: &[(&str, &str)],
    path: &Path,
) -> Result<(), String> {
    let permissions = json_file::object(root, "permissions", path)?;
    for (list, rule) in new_rules {
        let rules = permissions
            .entry(*list)
            .or_insert_with(|| Value::Array(Vec::new()))
            .as_array_mut()
            .ok_or_else(|| format!("\"permissions.{list}\" in {} isn't a list", path.display()))?;
        let rule = Value::String((*rule).into());
        if !rules.contains(&rule) {
            rules.push(rule);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir::TestDir;
    use serde_json::json;
    use std::fs;

    #[test]
    fn add_axon_rules_adds_each_rule_once_and_keeps_other_settings() {
        let dir = TestDir::new("settings");
        let path = dir.join("settings.json");
        fs::write(
            &path,
            r#"{"zebra": 1, "permissions": {"defaultMode": "auto", "allow": ["Edit(~/.axon/**)", "Bash(ls)"], "deny": ["Edit(~/.axon/*/journal.md)", "Edit(~/.axon/*/.state/**)"]}, "apple": 2}"#,
        )
        .unwrap();

        assert!(add_axon_rules(&path).unwrap());
        assert!(!add_axon_rules(&path).unwrap());

        let text = fs::read_to_string(&path).unwrap();
        let value: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            value["permissions"]["allow"],
            serde_json::json!([
                "Bash(ls)",
                "Bash(axon journal *)",
                "Bash(axon handoff-save *)"
            ])
        );
        assert_eq!(
            value["permissions"]["deny"],
            serde_json::json!([
                "Edit(~/.axon/*/axon.code-workspace)",
                "Edit(~/.axon/*/axon.settings.json)",
                "Edit(~/.axon/axon.settings.json)",
                "Edit(~/.axon/manager/**)",
                "Edit(~/.axon/*/records/**)",
                "Edit(~/.local/share/axon/**)"
            ])
        );
        assert_eq!(
            value["permissions"]["ask"],
            serde_json::json!([
                "Edit(~/.axon/*/CLAUDE.md)",
                "Edit(~/.axon/*/.claude/**)",
                "Bash(axon add-folder *)",
                "Bash(*/axon add-folder *)",
                "Bash(axon new *)",
                "Bash(*/axon new *)",
                "Bash(axon trust *)",
                "Bash(*/axon trust *)",
                "Bash(axon remove *)",
                "Bash(*/axon remove *)",
                "Bash(axon manager *)",
                "Bash(*/axon manager *)",
                "Bash(axon handoff *)",
                "Bash(*/axon handoff *)",
                "Bash(axon nightly *)",
                "Bash(*/axon nightly *)",
                "Bash(axon stop *)",
                "Bash(*/axon stop)",
                "Bash(*/axon stop *)",
                "Bash(axon restart *)",
                "Bash(*/axon restart)",
                "Bash(*/axon restart *)",
                "Bash(axon uninstall *)",
                "Bash(*/axon uninstall)",
                "Bash(*/axon uninstall *)",
                "Bash(axon journal every *)",
                "Bash(*/axon journal every *)"
            ])
        );
        assert_eq!(value["permissions"]["defaultMode"], "auto");
        assert!(has_axon_rules(&value));

        let copy = dir.join("copy.json");
        fs::copy(&path, &copy).unwrap();
        remove_axon_rules(&copy).unwrap();
        let left = json_file::read(&copy).unwrap();
        assert!(!has_axon_rules(&left));
        let expected = json!({"defaultMode": "auto", "allow": ["Bash(ls)"], "deny": [], "ask": []});
        assert_eq!(left["permissions"], expected);
        assert!(
            text.find("zebra").unwrap() < text.find("apple").unwrap(),
            "key order changed"
        );
    }

    #[test]
    fn sync_sets_the_folders_and_keeps_the_rest() {
        let dir = TestDir::new("sync");
        let path = dir.join(".claude/settings.json");
        fs::create_dir_all(dir.join(".claude")).unwrap();
        let old = r#"{"model": "x", "permissions": {"additionalDirectories": ["/old"], "ask": ["Bash(ls)"]}}"#;
        fs::write(&path, old).unwrap();
        let mut project = Project {
            name: "site".into(),
            dir: dir.to_path_buf(),
            code_dirs: vec!["/a".into(), "/b".into()],
        };
        sync(&project).unwrap();
        sync(&project).unwrap();
        let value = json_file::read(&path).unwrap();
        assert_eq!(value["model"], "x");
        let permissions = &value["permissions"];
        assert_eq!(permissions["additionalDirectories"], json!(["/a", "/b"]));
        let ask = json!(["Bash(ls)", "Bash(axon off *)", "Bash(*/axon off *)"]);
        assert_eq!(permissions["ask"], ask);

        // The manager turns projects off by itself.
        fs::remove_file(&path).unwrap();
        project.name = MANAGER.into();
        sync(&project).unwrap();
        assert!(json_file::read(&path).unwrap()["permissions"]["ask"].is_null());
    }
}
