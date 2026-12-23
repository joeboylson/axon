//! Every file and folder outside this repo that Axon reads or writes.

use std::path::{Path, PathBuf};

/// Every file and folder outside this repo that Axon reads or writes.
pub struct Paths {
    pub home: PathBuf,
    /// `~/.axon`, which holds one folder per project.
    pub axon_dir: PathBuf,
}

impl Paths {
    pub fn new(home: PathBuf) -> Self {
        let axon_dir = home.join(".axon");
        Paths { home, axon_dir }
    }

    pub fn from_env() -> Result<Self, String> {
        let home = std::env::var_os("HOME").ok_or("HOME is not set")?;
        Ok(Self::new(home.into()))
    }

    /// Axon's settings that aren't about one project.
    pub fn global_settings(&self) -> PathBuf {
        self.axon_dir.join(crate::project::SETTINGS_FILE)
    }

    /// The newest version, as of when this file was written.
    pub fn newest_version(&self) -> PathBuf {
        self.axon_dir.join(".newest-version")
    }

    /// Its time is that of the last nightly restart.
    pub fn last_nightly(&self) -> PathBuf {
        self.axon_dir.join(".last-nightly")
    }

    /// Where the manager session runs.
    pub fn manager_dir(&self) -> PathBuf {
        self.axon_dir.join(crate::project::MANAGER)
    }

    /// Where Linux keeps this computer's name. Other systems don't have it.
    pub fn machine_name(&self) -> PathBuf {
        "/proc/sys/kernel/hostname".into()
    }

    /// Claude Code's own state file. It records which folders are trusted.
    pub fn claude_json(&self) -> PathBuf {
        self.home.join(".claude.json")
    }

    /// Where Claude Code notes which conversation `claude remote-control` should
    /// bring back in `dir`. It names the folder after the path.
    pub fn conversation_record(&self, dir: &Path) -> PathBuf {
        let name: String = dir
            .to_string_lossy()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        self.home
            .join(".claude/projects")
            .join(name)
            .join("bridge-pointer.json")
    }

    /// Where Axon keeps its Claude Code plugin.
    pub fn plugin_dir(&self) -> PathBuf {
        self.home.join(".local/share/axon/plugin")
    }

    /// The systemd or launchd file that runs Axon in the background.
    pub fn service_file(&self) -> PathBuf {
        self.home.join(crate::service::FILE)
    }

    /// Only one Axon may keep sessions running at a time. It holds a lock on
    /// this file while it runs.
    pub fn lock_file(&self) -> PathBuf {
        self.axon_dir.join(".lock")
    }

    /// The user's Claude Code settings, which apply to every session.
    pub fn user_settings(&self) -> PathBuf {
        self.home.join(".claude").join("settings.json")
    }
}
