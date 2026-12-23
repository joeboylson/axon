//! `axon install`: sets up everything Axon needs besides the program itself.
//! Safe to run again, and `axon update` does so after every update.

use crate::manager;
use crate::paths::Paths;
use crate::plugin;
use crate::project::GlobalSettings;
use crate::prompt::confirm;
use crate::service;
use crate::settings;
use crate::supervisor;
use std::fs;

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
    match plugin::install(paths) {
        Ok(()) => println!("✔ the axon plugin is installed and up to date"),
        Err(e) => println!("✘ couldn't set up the axon plugin, carrying on without it: {e}"),
    }

    if let Err(e) = manager::refresh(paths) {
        println!("✘ couldn't update the manager, carrying on without it: {e}");
    }

    println!();
    if service::is_enabled() {
        if !service::is_running() {
            check_nothing_else_runs(paths)?;
        }
        // Restarting comes last: when a session runs `axon update`, it stops
        // that session, and this program with it.
        println!("Restarting Axon in the background. Sessions reconnect in a moment.");
        return service::install(paths);
    }
    if confirm("Run Axon in the background, and start it each time you log in?") {
        check_nothing_else_runs(paths)?;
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

/// The background copy would stop at once if another one is running.
fn check_nothing_else_runs(paths: &Paths) -> Result<(), String> {
    supervisor::lock(paths).map(drop).map_err(|e| {
        format!("{e}. Stop it, then run `axon install` again to run it in the background")
    })
}
