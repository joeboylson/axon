//! `axon setup`: one-time setup. Safe to run again.

use crate::paths::Paths;
use crate::prompt::confirm;
use crate::service;
use crate::settings;
use std::fs;
use std::process::Command;

/// Where this repo lives. The plugin is installed from here.
const REPO_DIR: &str = env!("CARGO_MANIFEST_DIR");

pub fn run(paths: &Paths) -> Result<(), String> {
    fs::create_dir_all(&paths.axon_dir)
        .map_err(|e| format!("can't create {}: {e}", paths.axon_dir.display()))?;
    println!("✔ {} exists", paths.axon_dir.display());

    let user_settings = paths.user_settings();
    let rule = settings::AXON_EDIT_RULE;
    if settings::allow_axon_edits(&user_settings)? {
        println!("✔ added {rule} to {}", user_settings.display());
    } else {
        println!("✔ {} already allows {rule}", user_settings.display());
    }

    // `marketplace add` fails if it's already added, which is fine.
    claude(&["plugin", "marketplace", "add", REPO_DIR]);
    if !claude(&["plugin", "install", "axon@axon"]) {
        return Err("couldn't install the axon plugin (see above)".into());
    }
    println!("✔ installed the axon plugin from {REPO_DIR}");

    println!();
    if confirm("Run Axon in the background, and start it each time you log in?") {
        service::install(&paths.service_file())?;
        println!("✔ Axon is running in the background");
        println!("  see what it's doing: journalctl --user -u axon -f");

        if confirm("Also start it when the computer boots, before you log in?") {
            service::start_at_boot()?;
            println!("✔ Axon will start when the computer boots");
        }
    } else {
        println!("Skipped. Run `axon` in a terminal to start your sessions.");
    }

    println!("\nAdd projects with `axon new <name> <folder>...`.");
    Ok(())
}

/// Runs a `claude` command, showing its output. Returns whether it worked.
fn claude(args: &[&str]) -> bool {
    match Command::new("claude").args(args).status() {
        Ok(status) => status.success(),
        Err(e) => {
            eprintln!("can't run claude: {e}");
            false
        }
    }
}
