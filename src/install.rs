//! `axon install`: sets up everything Axon needs besides the program itself.
//! Safe to run again, and `axon update` does so after every update.

use crate::claude::{self, SignIn};
use crate::manager;
use crate::paths::Paths;
use crate::plugin;
use crate::project::{self, GlobalSettings};
use crate::prompt::{NobodyThere, confirm};
use crate::service;
use crate::settings;
use crate::supervisor;
use std::fs;

pub fn run(paths: &Paths, verbose: bool) -> Result<(), String> {
    // Without Claude Code there's nothing to set up. Any other problem with it
    // can be fixed later, so it doesn't get in the way of an update.
    let sign_in = claude::sign_in();
    if let (SignIn::NoClaude, Some(problem)) = (&sign_in, sign_in.problem()) {
        return Err(problem.into());
    }
    if sign_in == SignIn::Fine {
        println!("✔ found Claude Code, and you're signed in");
    }

    fs::create_dir_all(&paths.axon_dir)
        .map_err(|e| format!("can't create {}: {e}", paths.axon_dir.display()))?;
    settings::add_axon_rules(&paths.user_settings())?;
    let count = settings::AXON_RULES.len();
    println!("✔ Claude has Axon's {count} safety rules");
    if verbose {
        for (list, rule) in settings::AXON_RULES {
            println!("    {list}: {rule}");
        }
    }

    // Sessions run fine without the plugin, so don't let it stop the rest.
    match plugin::install(paths) {
        Ok(()) => println!("✔ Claude has Axon's plugin"),
        Err(e) => println!("✘ couldn't set up Axon's plugin, carrying on without it: {e}"),
    }
    if let Err(e) = manager::refresh(paths) {
        println!("✘ couldn't update the manager, carrying on without it: {e}");
    }

    if service::is_enabled() {
        if !service::is_running() {
            check_nothing_else_runs(paths)?;
        }
        mention(&sign_in);
        // Restarting comes last: when a session runs `axon update`, it stops
        // that session, and this program with it.
        println!("✔ restarting Axon. Sessions reconnect in a moment");
        return service::install(paths);
    }
    ask_the_rest(paths)?;
    mention(&sign_in);
    if project::names(paths).is_empty() {
        println!("\nNext, go to a project's folder and run: axon new");
    }
    Ok(())
}

fn mention(sign_in: &SignIn) {
    if let Some(problem) = sign_in.problem() {
        println!("\n✘ {problem}");
    }
}

fn ask_the_rest(paths: &Paths) -> Result<(), String> {
    println!();
    let question = "Run Axon in the background, and start it each time you log in?";
    match confirm(question, true) {
        Ok(true) => {
            check_nothing_else_runs(paths)?;
            service::install(paths)?;
            println!("✔ Axon is running in the background");
        }
        Ok(false) => println!("Fine. To do that later: axon start"),
        Err(NobodyThere) => {
            println!("Axon isn't running yet. To start it in the background: axon start");
            return Ok(());
        }
    }
    if service::CAN_START_AT_BOOT
        && service::is_enabled()
        && confirm(
            "Start it when the computer boots too, before you log in?",
            false,
        ) == Ok(true)
    {
        service::start_at_boot()?;
        println!("✔ Axon starts when the computer boots");
    }
    let has_manager =
        GlobalSettings::read(paths).is_ok_and(|settings| settings.manager_session_enabled);
    let question = "Add a manager, so you can manage Axon by chatting with Claude?";
    if !has_manager && confirm(question, false) == Ok(true) {
        manager::on(paths)?;
    }
    Ok(())
}

/// The background copy would stop at once if another one is running.
fn check_nothing_else_runs(paths: &Paths) -> Result<(), String> {
    supervisor::lock(paths).map(drop).map_err(|e| {
        format!("{e}. Stop it, then run `axon install` again to run it in the background")
    })
}
