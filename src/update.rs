//! `axon update`: gets the newest release from GitHub.

use crate::command;
use crate::paths::Paths;
use std::fs;
use std::io::IsTerminal;
use std::process::Command;
use std::time::{Duration, SystemTime};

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
        println!("  If the last update didn't finish: axon install");
        return Ok(());
    }

    // The new version knows best what it needs, so let it do the rest.
    println!();
    command::run(&[&axon.display().to_string(), "install"])
        .map_err(|e| format!("{e}. Axon itself is updated; run `axon install` to finish"))
}

/// Says so when there's a newer version, at most one lookup a day. Only for a
/// person: a script has no use for it.
pub fn mention_new_version(paths: &Paths) {
    if !std::io::stdout().is_terminal() || std::env::var_os("AXON_NO_UPDATE_CHECK").is_some() {
        return;
    }
    let cache = paths.newest_version();
    let is_recent = fs::metadata(&cache)
        .and_then(|meta| meta.modified())
        .is_ok_and(|time| time.elapsed().unwrap_or_default() < Duration::from_secs(24 * 60 * 60));
    if !is_recent {
        // Kept even if it's empty, so being offline isn't slow every time.
        let _ = fs::write(&cache, look_up_newest().unwrap_or_default());
    }
    let newest = fs::read_to_string(&cache).unwrap_or_default();
    let current = env!("CARGO_PKG_VERSION");
    if is_newer(&newest, current) {
        println!("\nAxon {newest} is out (you have {current}). To get it: axon update");
    }
}

/// GitHub sends a request for the latest release on to one like `.../tag/v0.15.0`.
fn look_up_newest() -> Option<String> {
    let page = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases/latest");
    let output = Command::new("curl")
        .args([
            "-fsSL",
            "--max-time",
            "2",
            "-o",
            "/dev/null",
            "-w",
            "%{url_effective}",
        ])
        .arg(page)
        .output()
        .ok()?;
    let address = String::from_utf8(output.stdout).ok()?;
    let (_, version) = address.rsplit_once("/tag/v")?;
    version_numbers(version).map(|_| version.to_string())
}

fn is_newer(version: &str, than: &str) -> bool {
    version_numbers(version) > version_numbers(than)
}

fn version_numbers(text: &str) -> Option<Vec<u32>> {
    text.split('.').map(|number| number.parse().ok()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions_as_numbers() {
        assert!(is_newer("0.10.0", "0.9.9") && is_newer("1.0.0", "0.99.0"));
        for not_newer in ["0.15.0", "0.14.9", "", "nonsense"] {
            assert!(!is_newer(not_newer, "0.15.0"), "{not_newer:?}");
        }
    }
}
