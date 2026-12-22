mod add_folder;
mod command;
mod install;
mod json_file;
mod new;
mod paths;
mod project;
mod prompt;
mod service;
mod settings;
mod supervisor;
mod trust;
mod update;

use paths::Paths;
use std::process::ExitCode;

const USAGE: &str = "usage: axon [command]

  axon                           keep a Claude session running for every project in ~/.axon
  axon list                      show each project and the code folders its session works in
  axon new <name> <folder>...    create a project in ~/.axon for one or more code folders
  axon add-folder <name> <folder>...
                                 give a project more code folders
  axon install                   set up ~/.axon, Claude's rules for it, the plugin and the background service
  axon update                    get the newest Axon from GitHub";

fn main() -> ExitCode {
    match run(std::env::args().skip(1).collect()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("axon: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: Vec<String>) -> Result<(), String> {
    let paths = Paths::from_env()?;
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        [] => keep_running(&paths),
        ["list"] => list(&paths),
        ["new", name, folders @ ..] => new::run(&paths, name, folders),
        ["add-folder", name, folders @ ..] => add_folder::run(&paths, name, folders),
        ["install"] => install::run(&paths),
        ["update"] => update::run(),
        _ => Err(USAGE.into()),
    }
}

fn keep_running(paths: &Paths) -> Result<(), String> {
    // Two copies would start every session twice. The lock lasts until this
    // process ends, so hold the file open for the whole run.
    let lock = std::fs::File::create(paths.lock_file())
        .map_err(|e| format!("can't create {}: {e}", paths.lock_file().display()))?;
    if lock.try_lock().is_err() {
        return Err("Axon is already running. If it's the background one, see it with `systemctl --user status axon`".into());
    }

    supervisor::run(paths)
}

fn list(paths: &Paths) -> Result<(), String> {
    let found = project::load_all(paths)?;
    for problem in &found.problems {
        eprintln!("{problem}");
    }
    for p in &found.projects {
        println!("{}  ({})", p.name, p.dir.display());
        for dir in &p.code_dirs {
            println!("  {}", dir.display());
        }
    }
    Ok(())
}
