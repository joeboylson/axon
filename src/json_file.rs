//! Careful edits to JSON files that Claude Code also reads and writes.

use serde_json::{Map, Value};
use std::fs;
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
fn write_whole(path: &Path, text: &str) -> std::io::Result<()> {
    let parent = path.parent().map(PathBuf::from).unwrap_or_default();
    fs::create_dir_all(&parent)?;
    let file_name = path.file_name().unwrap_or_default().to_string_lossy();
    let temp = parent.join(format!(".{file_name}.axon-{}", std::process::id()));
    fs::write(&temp, text)?;
    if let Ok(meta) = fs::metadata(path) {
        fs::set_permissions(&temp, meta.permissions())?;
    }
    fs::rename(&temp, path)
}
