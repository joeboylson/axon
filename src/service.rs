//! Runs Axon in the background with systemd, which comes with Linux. One user
//! service keeps Axon running after the terminal closes and starts it each time
//! the user logs in. "Linger" also starts it when the computer boots, before
//! anyone logs in.

use std::fs;
use std::path::Path;
use std::process::Command;

pub const NAME: &str = "axon.service";

/// Writes the service file and starts Axon in the background. Safe to run
/// again: it rewrites the file and restarts Axon so changes take effect.
pub fn install(service_file: &Path) -> Result<(), String> {
    let axon = std::env::current_exe().map_err(|e| format!("can't find the axon program: {e}"))?;
    // systemd starts services with a bare PATH, so pass on this one, which can
    // find `claude`.
    let path = std::env::var("PATH").unwrap_or_default();

    let text = format!(
        "[Unit]
Description=Axon: keeps a Claude Code session running for each project in ~/.axon
After=network-online.target

[Service]
ExecStart={axon}
Restart=on-failure
RestartSec=5
Environment=PATH={path}

[Install]
WantedBy=default.target
",
        axon = axon.display(),
    );

    let parent = service_file.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(parent)
        .and_then(|_| fs::write(service_file, text))
        .map_err(|e| format!("can't write {}: {e}", service_file.display()))?;

    run(&["systemctl", "--user", "daemon-reload"])?;
    run(&["systemctl", "--user", "enable", NAME])?;
    run(&["systemctl", "--user", "restart", NAME])
}

/// Lets the user's services start when the computer boots, before login.
pub fn start_at_boot() -> Result<(), String> {
    run(&["loginctl", "enable-linger"])
}

fn run(command: &[&str]) -> Result<(), String> {
    let status = Command::new(command[0])
        .args(&command[1..])
        .status()
        .map_err(|e| format!("can't run {}: {e}", command[0]))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("`{}` failed ({status})", command.join(" ")))
    }
}
