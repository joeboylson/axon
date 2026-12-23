//! Runs Axon in the background: with systemd on Linux and launchd on a Mac. Both
//! come with the system, keep Axon running after the terminal closes, and start
//! it each time the user logs in.

use crate::paths::Paths;
use std::fs;
use std::path::Path;

pub use system::{
    CAN_START_AT_BOOT, FILE, LOG, RESTART, STATUS, is_enabled, is_running, start_at_boot,
};

/// Sets Axon up to run in the background, and starts it. Safe to run again: it
/// restarts Axon so changes take effect.
pub fn install(paths: &Paths) -> Result<(), String> {
    let axon = std::env::current_exe().map_err(|e| format!("can't find the axon program: {e}"))?;
    // Services start with a bare PATH, so pass on this one, which can find
    // `claude`.
    let path = clean_path(&std::env::var("PATH").unwrap_or_default(), &paths.home);
    if !path
        .split(':')
        .any(|dir| Path::new(dir).join("claude").is_file())
    {
        return Err(
            "can't find `claude` in your PATH, so no session could start. Nothing changed".into(),
        );
    }
    system::install(paths, &axon.display().to_string(), &path)
}

fn write_file(file: &Path, text: &str) -> Result<(), String> {
    fs::create_dir_all(file.parent().unwrap_or(Path::new(".")))
        .and_then(|_| fs::write(file, text))
        .map_err(|e| format!("can't write {}: {e}", file.display()))
}

#[cfg(not(target_os = "macos"))]
mod system {
    use super::write_file;
    use crate::command::run;
    use crate::paths::Paths;
    use std::process::Command;

    const NAME: &str = "axon.service";
    /// Inside the home folder.
    pub const FILE: &str = ".config/systemd/user/axon.service";
    pub const LOG: &str = "journalctl --user -u axon -n 50 --no-pager";
    pub const RESTART: &str = "systemctl --user restart axon";
    pub const STATUS: &str = "systemctl --user status axon";
    pub const CAN_START_AT_BOOT: bool = true;

    /// Whether the user has Axon set to run in the background. It isn't if they
    /// turned it off, even though the service file is still there.
    pub fn is_enabled() -> bool {
        Command::new("systemctl")
            .args(["--user", "is-enabled", "--quiet", NAME])
            .status()
            .is_ok_and(|status| status.success())
    }

    pub fn is_running() -> bool {
        Command::new("systemctl")
            .args(["--user", "is-active", "--quiet", NAME])
            .status()
            .is_ok_and(|status| status.success())
    }

    /// Quotes a value for a service file, where some characters mean something.
    pub fn quote(text: &str) -> String {
        let text = text.replace('\\', r"\\").replace('"', "\\\"");
        format!("\"{}\"", text.replace('%', "%%"))
    }

    pub fn install(paths: &Paths, axon: &str, path: &str) -> Result<(), String> {
        let axon = quote(axon);
        let path = quote(&format!("PATH={path}"));
        let text = format!(
            "[Unit]
Description=Axon: keeps a Claude Code session running for each project in ~/.axon

[Service]
ExecStart={axon}
Restart=on-failure
RestartSec=5
Environment={path}

[Install]
WantedBy=default.target
"
        );
        write_file(&paths.service_file(), &text)?;
        run(&["systemctl", "--user", "daemon-reload"])?;
        run(&["systemctl", "--user", "enable", NAME])?;
        run(&["systemctl", "--user", "restart", NAME])
    }

    /// "Linger" starts the user's services when the computer boots, before
    /// anyone logs in.
    pub fn start_at_boot() -> Result<(), String> {
        run(&["loginctl", "enable-linger"])
    }
}

#[cfg(target_os = "macos")]
mod system {
    use super::write_file;
    use crate::paths::Paths;
    use crate::project::{MANAGER_VARIABLE, PROJECT_VARIABLE};
    use std::process::Command;
    use std::thread::sleep;
    use std::time::Duration;

    const LABEL: &str = "dev.axon.agent";
    /// Inside the home folder.
    pub const FILE: &str = "Library/LaunchAgents/dev.axon.agent.plist";
    pub const LOG: &str = "tail -n 50 ~/Library/Logs/axon.log";
    pub const RESTART: &str = "launchctl kickstart -k gui/$(id -u)/dev.axon.agent";
    pub const STATUS: &str = "launchctl print gui/$(id -u)/dev.axon.agent";
    /// macOS only does that for programs that run as the whole computer.
    pub const CAN_START_AT_BOOT: bool = false;

    pub fn start_at_boot() -> Result<(), String> {
        Err("a Mac can't start Axon before you log in".into())
    }

    /// Runs `launchctl`, and returns what it printed if it failed.
    fn launchctl(args: &[&str]) -> Result<(), String> {
        let output = Command::new("launchctl")
            .args(args)
            .output()
            .map_err(|e| format!("can't run launchctl: {e}"))?;
        if output.status.success() {
            Ok(())
        } else {
            let text = String::from_utf8_lossy(&output.stderr);
            Err(format!(
                "`launchctl {}` failed: {}",
                args.join(" "),
                text.trim()
            ))
        }
    }

    /// Where launchd keeps the programs of the user who's logged in.
    fn domain() -> Result<String, String> {
        let output = Command::new("id").arg("-u").output();
        let output = output.map_err(|e| format!("can't run id: {e}"))?;
        Ok(format!(
            "gui/{}",
            String::from_utf8_lossy(&output.stdout).trim()
        ))
    }

    pub fn is_running() -> bool {
        let output = domain().ok().and_then(|domain| {
            let service = format!("{domain}/{LABEL}");
            let args = ["print", &service];
            Command::new("launchctl").args(args).output().ok()
        });
        output.is_some_and(|output| {
            String::from_utf8_lossy(&output.stdout).contains("state = running")
        })
    }

    pub fn is_enabled() -> bool {
        domain().is_ok_and(|domain| launchctl(&["print", &format!("{domain}/{LABEL}")]).is_ok())
    }

    pub fn install(paths: &Paths, axon: &str, path: &str) -> Result<(), String> {
        let log = paths.home.join("Library/Logs/axon.log");
        let text = plist(axon, path, &log.display().to_string());
        let file = paths.service_file();
        let domain = domain()?;
        let service = format!("{domain}/{LABEL}");

        // Changing the settings means unloading Axon first. In one of its own
        // sessions that would stop this program too, before it can load it
        // again. So keep the old settings there, and only restart.
        let in_session = [PROJECT_VARIABLE, MANAGER_VARIABLE]
            .iter()
            .any(|name| std::env::var_os(name).is_some());
        let is_same = std::fs::read_to_string(&file).is_ok_and(|old| old == text);
        if is_enabled() && (is_same || in_session) {
            if !is_same {
                println!("Run `axon install` in a terminal too, to update the service's settings.");
            }
            return launchctl(&["kickstart", "-k", &service]);
        }

        write_file(&file, &text)?;
        // Fails if it wasn't loaded, which is fine.
        let _ = launchctl(&["bootout", &service]);
        // Unloading takes a moment, and loading fails until it's done.
        let load = || launchctl(&["bootstrap", &domain, &file.display().to_string()]);
        let mut result = load();
        for _ in 0..20 {
            if result.is_ok() {
                break;
            }
            sleep(Duration::from_millis(500));
            result = load();
        }
        result
    }

    fn plist(axon: &str, path: &str, log: &str) -> String {
        let [axon, path, log] = [axon, path, log].map(|text| {
            text.replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
        });
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>{LABEL}</string>
  <key>ProgramArguments</key><array><string>{axon}</string></array>
  <key>EnvironmentVariables</key><dict><key>PATH</key><string>{path}</string></dict>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><dict><key>SuccessfulExit</key><false/></dict>
  <key>StandardOutPath</key><string>{log}</string>
  <key>StandardErrorPath</key><string>{log}</string>
</dict>
</plist>
"#
        )
    }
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

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn quote_keeps_special_characters_as_they_are() {
        assert_eq!(
            system::quote(r#"PATH=/a b:/50%:/c"d\e"#),
            r#""PATH=/a b:/50%%:/c\"d\\e""#
        );
    }
}
