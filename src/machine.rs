//! This computer's name.

use std::fs;
use std::path::Path;
use std::process::Command;

/// Reads it from `file`, where Linux keeps it, or asks `hostname` on a computer
/// that doesn't have that file, such as a Mac.
pub fn name(file: &Path) -> Option<String> {
    let tidy = |text: &str| Some(text.trim().to_string()).filter(|name| !name.is_empty());
    if let Some(name) = fs::read_to_string(file).ok().and_then(|text| tidy(&text)) {
        return Some(name);
    }
    // `-s` leaves out the network part, like `.local`.
    let output = Command::new("hostname").arg("-s").output().ok()?;
    tidy(&String::from_utf8_lossy(&output.stdout))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir::TestDir;

    #[test]
    fn finds_a_name_with_and_without_the_file() {
        let dir = TestDir::new("machine");
        let file = dir.join("hostname");
        // Some computers don't have the `hostname` program.
        if let Some(asked) = name(&file) {
            assert!(!asked.contains(['.', '\n']), "{asked:?}");
            fs::write(&file, "\n").unwrap();
            assert_eq!(name(&file), Some(asked));
        }
        fs::write(&file, "laptop\n").unwrap();
        assert_eq!(name(&file).as_deref(), Some("laptop"));
    }
}
