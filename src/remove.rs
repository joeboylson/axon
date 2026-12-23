//! `axon remove`: deletes a project's folder in `~/.axon`, after asking. The
//! running Axon then stops its session.

use crate::paths::Paths;
use crate::project;
use crate::prompt::{self, NobodyThere};
use std::fs;

pub fn run(paths: &Paths, name: &str, is_sure: bool) -> Result<(), String> {
    remove(paths, name, |question| match is_sure {
        true => Ok(true),
        false => prompt::confirm(question, false),
    })
}

/// Deletes the project only if `confirm` says yes.
fn remove(
    paths: &Paths,
    name: &str,
    confirm: impl FnOnce(&str) -> Result<bool, NobodyThere>,
) -> Result<(), String> {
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

    match confirm("Remove it for good?") {
        Ok(true) => {}
        Ok(false) => {
            println!("Left it alone.");
            return Ok(());
        }
        Err(NobodyThere) => {
            return Err(format!(
                "nobody can answer that here, so nothing was removed. If you're sure: axon remove {name} --yes"
            ));
        }
    }
    // This removes a link without following it.
    fs::remove_dir_all(&dir).map_err(problem)?;
    println!("✔ removed {name}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir::TestDir;

    #[test]
    fn removes_only_the_named_project_and_only_after_a_yes() {
        let home = TestDir::new("remove");
        let paths = Paths::new(home.to_path_buf());
        let (one, two) = (paths.axon_dir.join("one"), paths.axon_dir.join("two"));
        let (code, elsewhere) = (home.join("code/file"), home.join("elsewhere/file"));
        for file in [&one.join("file"), &two.join("file"), &code, &elsewhere] {
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, "").unwrap();
        }
        let linked = paths.axon_dir.join("linked");
        std::os::unix::fs::symlink(home.join("elsewhere"), &linked).unwrap();

        remove(&paths, "one", |_| Ok(false)).unwrap();
        assert!(remove(&paths, "one", |_| Err(NobodyThere)).is_err());
        assert!(one.join("file").exists());

        remove(&paths, "one", |_| Ok(true)).unwrap();
        assert!(!one.exists());

        remove(&paths, "linked", |_| Ok(true)).unwrap();
        assert!(!linked.is_symlink());

        assert!(remove(&paths, "..", |_| Ok(true)).is_err());
        for file in [&two.join("file"), &code, &elsewhere] {
            assert!(file.exists(), "deleted {}", file.display());
        }
    }
}
