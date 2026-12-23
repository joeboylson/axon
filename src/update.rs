//! `axon update`: gets the newest release from GitHub.

use crate::command;
use std::fs;
use std::process::Command;
use std::time::SystemTime;

/// Each release has its own `install.sh`, which knows how to get the program.
const NEWEST: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases/latest/download");

pub fn run() -> Result<(), String> {
    // Look this up first. Once the file is replaced, Linux reports the old one.
    let axon = std::env::current_exe().map_err(|e| format!("can't find the axon program: {e}"))?;
    let dir = axon
        .parent()
        .ok_or("can't find the axon program's folder")?;
    let changed_at = || -> Option<SystemTime> { fs::metadata(&axon).ok()?.modified().ok() };

    let before = changed_at();
    // Tests use a folder of their own.
    let from = std::env::var("AXON_DOWNLOADS").unwrap_or(NEWEST.into());
    // Get all of it before running any of it.
    let script = r#"script="$(curl -fsSL "$1/install.sh")" && printf '%s\n' "$script" | sh"#;
    let status = Command::new("sh")
        .args(["-c", script, "sh", &from])
        .env("AXON_DIR", dir)
        .env("AXON_UPDATE", "1")
        .status()
        .map_err(|e| format!("can't run sh: {e}"))?;
    if !status.success() {
        return Err("couldn't get the newest version, so nothing changed".into());
    }
    if changed_at() == before {
        println!("  If the last update didn't finish, run `axon install`.");
        return Ok(());
    }

    // The new version knows best what it needs, so let it do the rest.
    println!();
    command::run(&[&axon.display().to_string(), "install"])
        .map_err(|e| format!("{e}. Axon itself is updated; run `axon install` to finish"))
}
