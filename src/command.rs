//! Runs other programs, like `cargo` and `systemctl`.

use std::io::ErrorKind;
use std::process::Command;

/// Runs a program, showing its output. Fails if it's missing or reports failure.
pub fn run(command: &[&str]) -> Result<(), String> {
    let status = Command::new(command[0])
        .args(&command[1..])
        .status()
        .map_err(|e| cannot_run(command[0], &e))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("`{}` failed ({status})", command.join(" ")))
    }
}

/// Runs a program, and shows what it printed only if it fails.
pub fn run_quietly(command: &[&str]) -> Result<(), String> {
    let output = Command::new(command[0])
        .args(&command[1..])
        .output()
        .map_err(|e| cannot_run(command[0], &e))?;
    if output.status.success() {
        return Ok(());
    }
    let text = [output.stdout, output.stderr].concat();
    let text = String::from_utf8_lossy(&text);
    Err(format!("`{}` failed: {}", command.join(" "), text.trim()))
}

fn cannot_run(program: &str, e: &std::io::Error) -> String {
    match e.kind() {
        ErrorKind::NotFound => format!("can't find `{program}`. Is it installed?"),
        _ => format!("can't run {program}: {e}"),
    }
}
