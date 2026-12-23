//! Careful edits to JSON files that Claude Code also reads and writes.

use serde_json::{Map, Value};
use std::fs;
use std::io::{ErrorKind, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

/// Another program may be writing the same file. This is how often to start over
/// when that happens.
const TRIES: usize = 10;

/// Reads a JSON file, or an empty object if the file is missing.
pub fn read(path: &Path) -> Result<Value, String> {
    parse(path, read_text(path)?.as_deref())
}

fn read_text(path: &Path) -> Result<Option<String>, String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("can't read {}: {e}", path.display())),
    }
}

fn parse(path: &Path, text: Option<&str>) -> Result<Value, String> {
    text.map_or(Ok(Value::Object(Map::new())), serde_json::from_str)
        .map_err(|e| format!("can't parse {}: {e}", path.display()))
}

/// Reads a JSON file (or starts empty if it's missing), applies `change`, and
/// writes it back only if something changed. Key order is kept. Returns
/// whether the file changed. `change` runs again if another program changed the
/// file in the meantime.
pub fn edit(
    path: &Path,
    mut change: impl FnMut(&mut Map<String, Value>) -> Result<(), String>,
) -> Result<bool, String> {
    for _ in 0..TRIES {
        let old_text = read_text(path)?;
        let before = parse(path, old_text.as_deref())?;
        let mut after = before.clone();
        let root = after
            .as_object_mut()
            .ok_or_else(|| format!("{} isn't a JSON object", path.display()))?;
        change(root)?;
        if after == before {
            return Ok(false);
        }
        let text = serde_json::to_string_pretty(&after).map_err(|e| e.to_string())? + "\n";
        let is_same = || read_text(path).is_ok_and(|now| now == old_text);
        let written = write_whole(path, &text, is_same)
            .map_err(|e| format!("can't write {}: {e}", path.display()))?;
        if written {
            return Ok(true);
        }
    }
    Err(format!("{} keeps changing. Try again", path.display()))
}

/// Writes a whole JSON file, whatever was in it.
pub fn replace(path: &Path, value: &Value) -> Result<(), String> {
    write_whole(path, &format!("{value}\n"), || true)
        .map(|_| ())
        .map_err(|e| format!("can't write {}: {e}", path.display()))
}

/// Returns `map[key]` as an object, creating it if it's missing. `path` is
/// only used in the error message.
pub fn object<'a>(
    map: &'a mut Map<String, Value>,
    key: &str,
    path: &Path,
) -> Result<&'a mut Map<String, Value>, String> {
    map.entry(key)
        .or_insert_with(|| Value::Object(Map::new()))
        .as_object_mut()
        .ok_or_else(|| format!("\"{key}\" in {} isn't an object", path.display()))
}

/// Writes a temporary file next to `path`, then swaps it in, so Claude Code
/// never reads a half-written file. Keeps the old file's permissions.
/// If `path` is a link, changes the file it points to and keeps the link.
/// Changes nothing if `may_replace` says no at the last moment.
fn write_whole(path: &Path, text: &str, may_replace: impl Fn() -> bool) -> std::io::Result<bool> {
    let real_path = match fs::canonicalize(path) {
        Ok(real_path) => real_path,
        // Writing here would replace the link itself.
        Err(_) if path.is_symlink() => {
            return Err(std::io::Error::other("it's a link to a missing file"));
        }
        Err(_) => path.to_path_buf(),
    };
    let path = real_path.as_path();
    let parent = path.parent().map(PathBuf::from).unwrap_or_default();
    fs::create_dir_all(&parent)?;
    let file_name = path.file_name().unwrap_or_default().to_string_lossy();
    let temp = parent.join(format!(".{file_name}.axon-{}", std::process::id()));
    // Private from the start, since the original may be.
    fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .mode(0o600)
        .open(&temp)?
        .write_all(text.as_bytes())?;
    if let Ok(meta) = fs::metadata(path) {
        fs::set_permissions(&temp, meta.permissions())?;
    }
    if !may_replace() {
        fs::remove_file(&temp)?;
        return Ok(false);
    }
    fs::rename(&temp, path)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir::TestDir;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn edit_keeps_a_linked_file_linked() {
        let dir = TestDir::new("json");
        let real = dir.join("real.json");
        let link = dir.join("link.json");
        fs::write(&real, "{}").unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();

        edit(&link, |root| {
            root.insert("a".into(), Value::Bool(true));
            Ok(())
        })
        .unwrap();

        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(read(&real).unwrap(), serde_json::json!({"a": true}));
    }

    #[test]
    fn edit_keeps_what_another_program_wrote_meanwhile() {
        let dir = TestDir::new("json-race");
        let path = dir.join("a.json");
        fs::write(&path, r#"{"theirs": 1, "number": 9.306999999999999}"#).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        let mut runs = 0;
        edit(&path, |root| {
            runs += 1;
            if runs == 1 {
                fs::write(&path, r#"{"theirs": 2, "number": 9.306999999999999}"#).unwrap();
            }
            root.insert("ours".into(), Value::Bool(true));
            Ok(())
        })
        .unwrap();
        assert_eq!(runs, 2);
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"theirs\": 2") && text.contains("\"ours\": true"));
        assert!(text.contains("9.306999999999999"), "{text}");
        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        assert_eq!(fs::read_dir(&*dir).unwrap().count(), 1, "left a file");
    }

    #[test]
    fn edit_leaves_a_link_to_a_missing_file_alone() {
        let dir = TestDir::new("json-link");
        let link = dir.join("link.json");
        std::os::unix::fs::symlink(dir.join("missing"), &link).unwrap();
        let add = |root: &mut Map<String, Value>| {
            root.insert("a".into(), Value::Bool(true));
            Ok(())
        };
        assert!(edit(&link, add).is_err());
        assert!(link.is_symlink());
    }
}
