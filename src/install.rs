//! `axon install`: sets up everything Axon needs besides the program itself.
//! Safe to run again, and `axon update` does so after every update.

use crate::command;
use crate::manager;
use crate::paths::Paths;
use crate::project::GlobalSettings;
use crate::prompt::confirm;
use crate::service;
use crate::settings;
use crate::supervisor;
use std::fs;
use std::process::Command;

/// Axon's GitHub page, from `Cargo.toml`. The program and the plugin both come
/// from here.
pub const REPO: &str = env!("CARGO_PKG_REPOSITORY");

pub fn run(paths: &Paths) -> Result<(), String> {
    fs::create_dir_all(&paths.axon_dir)
        .map_err(|e| format!("can't create {}: {e}", paths.axon_dir.display()))?;
    println!("✔ {} exists", paths.axon_dir.display());

    let user_settings = paths.user_settings();
    if settings::add_axon_rules(&user_settings)? {
        println!("✔ {} now has these rules:", user_settings.display());
        for (list, rule) in settings::AXON_RULES {
            println!("    {list}: {rule}");
        }
    } else {
        println!("✔ {} already has Axon's rules", user_settings.display());
    }

    // Sessions run fine without the plugin, so don't let it stop the rest.
    match install_plugin() {
        Ok(()) => println!("✔ the axon plugin is installed and up to date"),
        Err(e) => println!("✘ couldn't set up the axon plugin, carrying on without it: {e}"),
    }

    if let Err(e) = manager::refresh(paths) {
        println!("✘ couldn't update the manager, carrying on without it: {e}");
    }

    println!();
    if service::is_enabled() {
        // Restarting comes last: when a session runs `axon update`, it stops
        // that session, and this program with it.
        println!("Restarting Axon in the background. Sessions reconnect in a moment.");
        return service::install(paths);
    }
    if confirm("Run Axon in the background, and start it each time you log in?") {
        // The background copy would stop at once if another one is running.
        drop(supervisor::lock(paths).map_err(|e| {
            format!("{e}. Stop it, then run `axon install` again to run it in the background")
        })?);
        service::install(paths)?;
        println!("✔ Axon is running in the background");
        println!("  see what it's doing: {}", service::LOG);

        if service::CAN_START_AT_BOOT
            && confirm("Also start it when the computer boots, before you log in?")
        {
            service::start_at_boot()?;
            println!("✔ Axon will start when the computer boots");
        }
    } else {
        println!("Skipped. Run `axon` in a terminal to start your sessions.");
    }

    if GlobalSettings::read(paths).is_ok_and(|settings| !settings.manager_session_enabled)
        && confirm(
            "Keep a manager session running, so you can manage Axon by chatting with Claude?",
        )
    {
        manager::on(paths)?;
    }

    println!("\nAdd projects with `axon new <name> <folder>...`.");
    Ok(())
}

fn install_plugin() -> Result<(), String> {
    // This fails the first time, when Claude Code doesn't know the repo yet.
    // It may also know it as a local folder, for someone working on Axon.
    let known = Command::new("claude")
        .args(["plugin", "marketplace", "update", "axon"])
        .output()
        .is_ok_and(|output| output.status.success());
    if !known {
        let add = ["claude", "plugin", "marketplace", "add", REPO];
        if command::run(&add).is_err() {
            // Claude Code won't swap a local folder, such as a deleted clone,
            // for the GitHub address until the old entry is gone.
            println!("Replacing the old plugin source with {REPO}");
            command::run(&["claude", "plugin", "marketplace", "remove", "axon"])?;
            command::run(&add)?;
        }
    }
    // `install` skips a plugin that's already there, and `update` refreshes it.
    command::run(&["claude", "plugin", "install", "axon@axon"])?;
    command::run(&["claude", "plugin", "update", "axon@axon"])
}
