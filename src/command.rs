//! Runs other programs, like `cargo` and `systemctl`.

use std::io::ErrorKind;
use std::process::Command;

/// Runs a program, showing its output. Fails if it's missing or reports failure.
pub fn run(command: &[&str]) -> Result<(), String> {
    let status = Command::new(command[0])
        .args(&command[1..])
        .status()
        .map_err(|e| match e.kind() {
            ErrorKind::NotFound => format!("can't find `{}`. Is it installed?", command[0]),
            _ => format!("can't run {}: {e}", command[0]),
        })?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("`{}` failed ({status})", command.join(" ")))
    }
}
