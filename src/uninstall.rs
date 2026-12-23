//! `axon uninstall`: takes out what `axon install` put in. Projects stay.

use crate::command;
use crate::paths::Paths;
use crate::process;
use crate::prompt::{NobodyThere, confirm};
use crate::service;
use crate::settings;
use crate::supervisor;
use std::fs;

pub fn run(paths: &Paths, is_sure: bool) -> Result<(), String> {
    // Closing the sessions would stop this too, with half of it still there.
    if process::own_session().is_some() {
        return Err("this closes the session it runs in, so nothing was removed. Run it in a normal terminal: axon uninstall".into());
    }
    let axon = std::env::current_exe().map_err(|e| format!("can't find the axon program: {e}"))?;
    if supervisor::lock(paths).is_err() && !service::is_running() {
        return Err("Axon is running in a terminal. Press Ctrl+C there first".into());
    }
    println!("This removes:");
    println!("  the background service, which closes every session");
    println!("  Axon's Claude plugin");
    println!("  Axon's rules in {}", paths.user_settings().display());
    println!("  {}", axon.display());
    println!(
        "It keeps your code, and your projects in {}.",
        paths.axon_dir.display()
    );
    if !is_sure {
        match confirm("Remove Axon?", false) {
            Ok(true) => {}
            Ok(false) => {
                println!("Left it alone.");
                return Ok(());
            }
            Err(NobodyThere) => {
                return Err(
                    "nobody can answer that here, so nothing was removed. If you're sure: axon uninstall --yes".into(),
                );
            }
        }
    }

    service::uninstall(paths)?;
    println!("✔ removed the background service");
    match command::run_quietly(&["claude", "plugin", "marketplace", "remove", "axon"]) {
        Ok(()) => println!("✔ removed the plugin"),
        Err(e) => println!("✘ couldn't remove the plugin: {e}"),
    }
    settings::remove_axon_rules(&paths.user_settings())?;
    println!("✔ removed the rules");
    let own = paths.plugin_dir();
    let own = own.parent().unwrap_or(&own);
    if own.exists() {
        fs::remove_dir_all(own).map_err(|e| format!("can't delete {}: {e}", own.display()))?;
    }
    fs::remove_file(&axon).map_err(|e| format!("can't delete {}: {e}", axon.display()))?;
    println!("✔ removed the program");
    println!(
        "\nTo remove your project setups too, delete {}.",
        paths.axon_dir.display()
    );
    if service::CAN_START_AT_BOOT {
        println!("If Axon started at boot and nothing else needs that: loginctl disable-linger");
    }
    Ok(())
}
