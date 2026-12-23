//! `axon start`, `stop`, `restart` and `logs`: the same on every system.

use crate::command;
use crate::list::{self, State};
use crate::paths::Paths;
use crate::process;
use crate::project::{MANAGER, find_dir};
use crate::records;
use crate::service;
use crate::supervisor;
use std::fs;
use std::path::PathBuf;

const IN_A_TERMINAL: &str =
    "Axon is running in a terminal, not in the background. Press Ctrl+C there to stop it";

pub fn start(paths: &Paths) -> Result<(), String> {
    if supervisor::lock(paths).is_err() {
        println!("✔ Axon is already running");
        return Ok(());
    }
    if paths.service_file().exists() {
        service::start(paths)?;
    } else {
        service::install(paths)?;
    }
    println!("✔ Axon is running in the background, and starts each time you log in");
    println!("  See your projects: axon");
    Ok(())
}

pub fn stop(paths: &Paths) -> Result<(), String> {
    if supervisor::lock(paths).is_ok() {
        println!("✔ Axon isn't running");
        return Ok(());
    }
    if !service::is_running() {
        return Err(IN_A_TERMINAL.into());
    }
    service::stop()?;
    println!("✔ stopped Axon and every session. It starts again when you next log in");
    println!("  To start it now: axon start");
    Ok(())
}

pub fn restart(paths: &Paths) -> Result<(), String> {
    if supervisor::lock(paths).is_ok() {
        return start(paths);
    }
    if !service::is_running() {
        return Err(IN_A_TERMINAL.into());
    }
    // This comes last: from inside a session, it stops this program too.
    println!("Restarting Axon. Sessions reconnect in a moment.");
    service::restart()
}

/// Leaves a request for the running Axon, which looks every few seconds.
pub fn restart_project(paths: &Paths, name: &str) -> Result<(), String> {
    let dir = project_dir(paths, name)?;
    if supervisor::lock(paths).is_ok() {
        return Err("Axon isn't running. To start it: axon start".into());
    }
    match list::find(paths, name) {
        Ok((_, State::Off | State::TurningOff | State::NeedsTrust)) => {
            return Err(list::why_not_running(paths, name)?);
        }
        // One that's already running can restart with what Axon knew before.
        Err(e) if !process::is_served(&dir) => return Err(e),
        _ => {}
    }
    let file = records::restart_request(&dir);
    fs::create_dir_all(records::state(&dir))
        .and_then(|_| fs::write(&file, ""))
        .map_err(|e| format!("can't write {}: {e}", file.display()))?;
    println!("✔ {name} is restarting. Its open conversations come back in a moment");
    Ok(())
}

pub fn logs(paths: &Paths, name: Option<&str>, follow: bool) -> Result<(), String> {
    let Some(name) = name else {
        if supervisor::lock(paths).is_err() && !service::is_running() {
            return Err("Axon is running in a terminal. What it prints is there".into());
        }
        return service::show_log(paths, follow);
    };
    let log = records::log(&project_dir(paths, name)?);
    if !log.exists() {
        return Err(format!(
            "{name} hasn't had a session yet, so there's no log"
        ));
    }
    let log = log.display().to_string();
    let mut command = vec!["tail", "-n", "30"];
    if follow {
        command.push("-f");
    }
    command.push(&log);
    command::run(&command)
}

/// Like `find_dir`, but the manager counts too.
fn project_dir(paths: &Paths, name: &str) -> Result<PathBuf, String> {
    if name == MANAGER && paths.manager_dir().exists() {
        return Ok(paths.manager_dir());
    }
    find_dir(paths, name)
}

/// Whether the service started this program without saying `run`. Service files
/// from before 0.16 do, back when plain `axon` was what keeps sessions running.
/// shortcut: delete this once nobody updates from before 0.16.
pub fn is_old_service() -> bool {
    process::parent_is_service_manager()
}
