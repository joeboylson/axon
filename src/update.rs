//! `axon update`: gets the newest Axon from GitHub.

use crate::command;
use crate::install::REPO;
use std::fs;
use std::time::SystemTime;

pub fn run() -> Result<(), String> {
    // Look this up first. Once the file is replaced, Linux reports the old one.
    let axon = std::env::current_exe().map_err(|e| format!("can't find the axon program: {e}"))?;
    let changed_at = || -> Option<SystemTime> { fs::metadata(&axon).ok()?.modified().ok() };

    let before = changed_at();
    // Cargo leaves the program alone if there's nothing newer on GitHub.
    command::run(&["cargo", "install", "--locked", "--git", REPO])?;
    if changed_at() == before {
        println!("✔ nothing newer. {} is the same as before", axon.display());
        println!(
            "  If the last update didn't finish, or Cargo installed a new one somewhere else,"
        );
        println!("  run `axon install` with that one.");
        return Ok(());
    }

    // The new version knows best what it needs, so let it do the rest.
    println!("✔ got the newest Axon\n");
    command::run(&[&axon.display().to_string(), "install"])
        .map_err(|e| format!("{e}. Axon itself is updated; run `axon install` to finish"))
}
