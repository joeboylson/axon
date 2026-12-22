//! `axon nightly`: does a handoff for every project at a set time, if the user
//! turned that on.

use crate::handoff;
use crate::hook::{self, Request};
use crate::journal;
use crate::json_file;
use crate::paths::Paths;
use crate::process;
use crate::project::{self, GlobalSettings, MANAGER};
use crate::records;
use serde_json::Value;
use std::fs;
use std::path::Path;
use std::time::Duration;

/// If the computer was asleep or off at the set time, it can still happen this
/// much later. After that it waits for the next night, so it doesn't interrupt
/// the user in the morning.
const LATEST_MINUTES: u32 = 60;
const MINUTES_IN_A_DAY: u32 = 24 * 60;

pub fn on(paths: &Paths, time: Option<&str>) -> Result<(), String> {
    if let Some(time) = time {
        parse_time(time)?;
    }
    save(paths, true, time)?;
    let time = GlobalSettings::read(paths)?.nightly_restart_time;
    println!("✔ every night at {time}, projects with new work get a handoff and a fresh session");
    Ok(())
}

pub fn off(paths: &Paths) -> Result<(), String> {
    save(paths, false, None)?;
    println!("✔ nightly restarts are off. Axon won't restart sessions on a schedule");
    Ok(())
}

fn save(paths: &Paths, enabled: bool, time: Option<&str>) -> Result<(), String> {
    json_file::edit(&paths.global_settings(), |root| {
        root.insert("nightlyRestartEnabled".into(), Value::Bool(enabled));
        if let Some(time) = time {
            root.insert("nightlyRestartTime".into(), time.into());
        }
        Ok(())
    })?;
    Ok(())
}

/// Minutes since midnight, from a time like `03:00`.
pub fn parse_time(text: &str) -> Result<u32, String> {
    let number = |text: &str, limit: u32| {
        let is_two_digits = text.len() == 2 && text.bytes().all(|b| b.is_ascii_digit());
        text.parse()
            .ok()
            .filter(|n: &u32| is_two_digits && *n < limit)
    };
    text.split_once(':')
        .and_then(|(hours, minutes)| Some(number(hours, 24)? * 60 + number(minutes, 60)?))
        .ok_or_else(|| format!("\"{text}\" isn't a time. Use 24 hours, like 03:00 or 23:30"))
}

/// Starts tonight's handoffs if it's time. The running Axon calls this often.
pub fn run_if_due(paths: &Paths) -> Result<(), String> {
    let settings = GlobalSettings::read(paths)?;
    if !settings.nightly_restart_enabled {
        return Ok(());
    }
    let now = journal::now("%H:%M").map_err(|e| format!("can't tell the time: {e}"))?;
    let marker = paths.last_nightly();
    let last = hook::changed_at(&marker).and_then(|time| time.elapsed().ok());
    if !is_due(
        parse_time(&now)?,
        parse_time(&settings.nightly_restart_time)?,
        last,
    ) {
        return Ok(());
    }
    fs::write(&marker, "").map_err(|e| format!("can't write {}: {e}", marker.display()))?;

    for project in project::load_all(paths)?.projects {
        let dir = &project.dir;
        // The manager has no journal, so there's nothing to hand off.
        if project.name != MANAGER
            && process::is_served(dir)
            && hook::has_listener(dir)
            && !handoff::is_under_way(dir)
            && has_new_work(dir)
        {
            eprintln!("[{}] nightly restart, asking for a handoff", project.name);
            // The others still get theirs.
            if let Err(e) = hook::ask(dir, Request::Handoff) {
                eprintln!("[{}] {e}", project.name);
            }
        }
    }
    Ok(())
}

fn is_due(now: u32, set: u32, since_last: Option<Duration>) -> bool {
    // Counts past midnight, so 00:10 is 20 minutes after 23:50.
    let late = (now + MINUTES_IN_A_DAY - set) % MINUTES_IN_A_DAY;
    let already_done = since_last.is_some_and(|age| age < Duration::from_secs(2 * 60 * 60));
    late < LATEST_MINUTES && !already_done
}

/// Whether the journal has lines from after the last handoff. Without any, a
/// restart would only add another conversation to the user's list.
fn has_new_work(dir: &Path) -> bool {
    let last_note = fs::read_dir(records::handoffs(dir))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|note| hook::changed_at(&note.path()))
        .max();
    hook::changed_at(&records::journal(dir)).is_some_and(|time| last_note.is_none_or(|n| time > n))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir::TestDir;
    use std::fs::File;
    use std::time::SystemTime;

    #[test]
    fn reads_only_real_times() {
        assert_eq!(parse_time("00:00"), Ok(0));
        assert_eq!(parse_time("23:59"), Ok(1439));
        for bad in [
            "", "3:00", "24:00", "12:60", "12", "+1:00", "ab:cd", "03:00am",
        ] {
            assert!(parse_time(bad).is_err(), "allowed {bad:?}");
        }
    }

    #[test]
    fn is_due_once_a_night_for_an_hour() {
        let hours = |n: u64| Some(Duration::from_secs(n * 60 * 60));
        let (three, late_evening) = (180, 1430);
        assert!(!is_due(three - 1, three, None));
        assert!(is_due(three, three, None));
        assert!(is_due(three + 59, three, hours(23)));
        assert!(!is_due(three + 60, three, None));
        assert!(!is_due(three + 5, three, Some(Duration::from_secs(300))));
        assert!(is_due(10, late_evening, None), "past midnight");
        assert!(!is_due(late_evening - 1, late_evening, None));
    }

    #[test]
    fn only_projects_with_new_journal_lines_have_new_work() {
        let dir = TestDir::new("nightly");
        assert!(!has_new_work(&dir));
        let write = |name: &str, minutes_ago: u64| {
            let path = dir.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            let time = SystemTime::now() - Duration::from_secs(minutes_ago * 60);
            File::create(path).unwrap().set_modified(time).unwrap();
        };
        write("records/journal.log", 60);
        assert!(has_new_work(&dir));
        write("records/handoffs/a.md", 30);
        assert!(!has_new_work(&dir));
        write("records/journal.log", 10);
        assert!(has_new_work(&dir));
    }

    #[test]
    fn settings_are_checked_and_kept() {
        let home = TestDir::new("nightly-settings");
        let paths = Paths::new(home.to_path_buf());
        fs::create_dir_all(&paths.axon_dir).unwrap();
        assert!(
            !GlobalSettings::read(&paths)
                .unwrap()
                .nightly_restart_enabled
        );
        assert!(on(&paths, Some("25:00")).is_err());
        on(&paths, Some("23:30")).unwrap();
        off(&paths).unwrap();
        on(&paths, None).unwrap();
        let settings = GlobalSettings::read(&paths).unwrap();
        assert!(settings.nightly_restart_enabled && !settings.manager_session_enabled);
        assert_eq!(settings.nightly_restart_time, "23:30");
        fs::write(paths.global_settings(), r#"{"nightlyRestartTime": "3am"}"#).unwrap();
        assert!(GlobalSettings::read(&paths).is_err());
    }
}
