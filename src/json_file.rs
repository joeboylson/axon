//! Careful edits to JSON files that Claude Code also reads and writes.

use serde_json::{Map, Value};
use std::fs;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

/// Reads a JSON file, or an empty object if the file is missing.
pub fn read(path: &Path) -> Result<Value, String> {
    match fs::read_to_string(path) {
        Ok(text) => {
            serde_json::from_str(&text).map_err(|e| format!("can't parse {}: {e}", path.display()))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Value::Object(Map::new())),
        Err(e) => Err(format!("can't read {}: {e}", path.display())),
    }
}

/// Reads a JSON file (or starts empty if it's missing), applies `change`, and
/// writes it back only if something changed. Key order is kept. Returns
/// whether the file changed.
pub fn edit(
    path: &Path,
    change: impl FnOnce(&mut Map<String, Value>) -> Result<(), String>,
) -> Result<bool, String> {
    let before = read(path)?;
    let mut after = before.clone();
    let root = after
        .as_object_mut()
        .ok_or_else(|| format!("{} isn't a JSON object", path.display()))?;
    change(root)?;
    if after == before {
        return Ok(false);
    }

    let text = serde_json::to_string_pretty(&after).map_err(|e| e.to_string())? + "\n";
    write_whole(path, &text).map_err(|e| format!("can't write {}: {e}", path.display()))?;
    Ok(true)
}

/// Writes a whole JSON file, whatever was in it.
pub fn replace(path: &Path, value: &Value) -> Result<(), String> {
    write_whole(path, &format!("{value}\n"))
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
fn write_whole(path: &Path, text: &str) -> std::io::Result<()> {
    let real_path = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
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
    fs::rename(&temp, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir::TestDir;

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
}
