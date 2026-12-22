//! Runs Axon in the background with systemd, which comes with Linux. One user
//! service keeps Axon running after the terminal closes and starts it each time
//! the user logs in. "Linger" also starts it when the computer boots, before
//! anyone logs in.

use crate::command::run;
use crate::paths::Paths;
use std::fs;
use std::path::Path;
use std::process::Command;

pub const NAME: &str = "axon.service";

/// Whether the user has Axon set to run in the background. It isn't if they
/// turned it off, even though the service file is still there.
pub fn is_enabled() -> bool {
    Command::new("systemctl")
        .args(["--user", "is-enabled", "--quiet", NAME])
        .status()
        .is_ok_and(|status| status.success())
}

/// Writes the service file and starts Axon in the background. Safe to run
/// again: it rewrites the file and restarts Axon so changes take effect.
pub fn install(paths: &Paths) -> Result<(), String> {
    let service_file = &paths.service_file();
    let axon = std::env::current_exe().map_err(|e| format!("can't find the axon program: {e}"))?;
    // systemd starts services with a bare PATH, so pass on this one, which can
    // find `claude`.
    let path = clean_path(&std::env::var("PATH").unwrap_or_default(), &paths.home);

    let text = format!(
        "[Unit]
Description=Axon: keeps a Claude Code session running for each project in ~/.axon

[Service]
ExecStart={axon}
Restart=on-failure
RestartSec=5
Environment=\"PATH={path}\"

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

/// Drops repeats and Claude Code's own folders, which it adds for the commands it
/// runs. They'd end up here when Claude runs `axon update`. Claude Code itself
/// may be installed in `~/.claude/local`, though.
fn clean_path(path: &str, home: &Path) -> String {
    let private = home.join(".claude");
    let mut folders: Vec<&str> = Vec::new();
    for folder in path.split(':') {
        let is_private = Path::new(folder).starts_with(&private)
            && !Path::new(folder).starts_with(private.join("local"));
        if !folder.is_empty() && !is_private && !folders.contains(&folder) {
            folders.push(folder);
        }
    }
    folders.join(":")
}

/// Lets the user's services start when the computer boots, before login.
pub fn start_at_boot() -> Result<(), String> {
    run(&["loginctl", "enable-linger"])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_path_keeps_the_order_and_drops_what_does_not_belong() {
        let path = "/h/.claude/rm-guard/x:/h/bin:/usr/bin::/h/.claude/local:/h/bin:/h/.claudette";
        assert_eq!(
            clean_path(path, Path::new("/h")),
            "/h/bin:/usr/bin:/h/.claude/local:/h/.claudette"
        );
    }
}
