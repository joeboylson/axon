//! `axon remove`: deletes a project's folder in `~/.axon`, after asking. The
//! running Axon then stops its session.

use crate::paths::Paths;
use crate::project;
use crate::prompt;
use std::fs;

pub fn run(paths: &Paths, name: &str) -> Result<(), String> {
    remove(paths, name, prompt::confirm)
}

/// Deletes the project only if `confirm` says yes.
fn remove(paths: &Paths, name: &str, confirm: impl FnOnce(&str) -> bool) -> Result<(), String> {
    let dir = project::find_dir(paths, name)?;
    let problem = |e: std::io::Error| format!("{}: {e}", dir.display());

    if dir.is_symlink() {
        let real = fs::canonicalize(&dir).map_err(problem)?;
        println!("{} is a link. This removes only the link.", dir.display());
        println!("The files stay in {}.", real.display());
    } else {
        println!("This deletes {} and everything in it:", dir.display());
        let mut files = Vec::new();
        for entry in fs::read_dir(&dir).map_err(problem)? {
            files.push(entry.map_err(problem)?.file_name());
        }
        files.sort();
        for file in files {
            println!("  {}", file.to_string_lossy());
        }
    }
    println!("Your code folders are not touched. To only stop its session, use `axon off {name}`.");

    if !confirm("Remove it for good?") {
        println!("Left it alone.");
        return Ok(());
    }
    // This removes a link without following it.
    fs::remove_dir_all(&dir).map_err(problem)?;
    println!("✔ removed {name}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_only_the_named_project_and_only_after_a_yes() {
        let home = std::env::temp_dir().join(format!("axon-remove-test-{}", std::process::id()));
        let paths = Paths::new(home.clone());
        let (one, two) = (paths.axon_dir.join("one"), paths.axon_dir.join("two"));
        let (code, elsewhere) = (home.join("code/file"), home.join("elsewhere/file"));
        for file in [&one.join("file"), &two.join("file"), &code, &elsewhere] {
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, "").unwrap();
        }
        let linked = paths.axon_dir.join("linked");
        std::os::unix::fs::symlink(home.join("elsewhere"), &linked).unwrap();

        remove(&paths, "one", |_| false).unwrap();
        assert!(one.join("file").exists());

        remove(&paths, "one", |_| true).unwrap();
        assert!(!one.exists());

        remove(&paths, "linked", |_| true).unwrap();
        assert!(!linked.is_symlink());

        assert!(remove(&paths, "..", |_| true).is_err());
        for file in [&two.join("file"), &code, &elsewhere] {
            assert!(file.exists(), "deleted {}", file.display());
        }

        fs::remove_dir_all(&home).unwrap();
    }
}
