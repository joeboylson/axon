//! Reads the command and runs it.

mod add_folder;
mod command;
mod handoff;
mod hook;
mod install;
mod journal;
mod json_file;
mod machine;
mod manager;
mod new;
mod nightly;
mod paths;
mod plugin;
mod process;
mod project;
mod prompt;
mod records;
mod remove;
mod service;
mod settings;
mod supervisor;
mod switch;
#[cfg(test)]
mod test_dir;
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
  axon off <name> [--handoff]    stop a project's session and keep it off, with a handoff first if you like
  axon on <name>                 turn a project back on
  axon remove <name>             delete a project's folder in ~/.axon, after asking
  axon journal [name]            show what Claude noted down, for one project or all
  axon journal ask [name]        ask running sessions to add a line now
  axon journal every <name> <minutes>
                                 set how often Claude has to add a line, or 0 for never
  axon handoff <name>            swap a project's conversation for a fresh one that knows where it stopped
  axon nightly on [HH:MM]        do that for every project with new work, every night (03:00 if not given)
  axon nightly off               stop doing that
  axon manager on|off            keep a session running for managing Axon by chatting with Claude
  axon install                   set up ~/.axon, Claude's rules for it, the plugin and the background service
  axon update                    get the newest release from GitHub
  axon --version                 show which version this is";

/// Stops quietly when whatever reads the output has had enough, as with
/// `axon list | head -1`. Rust treats that as a crash.
fn stop_quietly_on_closed_output() {
    let show_crash = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |crash| {
        let is_closed_output = crash
            .payload()
            .downcast_ref::<String>()
            .is_some_and(|text| {
                text.starts_with("failed printing to stdout") && text.contains("Broken pipe")
            });
        if is_closed_output {
            // What a shell reports for a program that stopped for this reason.
            std::process::exit(141);
        }
        show_crash(crash);
    }));
}

fn main() -> ExitCode {
    stop_quietly_on_closed_output();
    match arguments().and_then(run) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("axon: {e}");
            ExitCode::FAILURE
        }
    }
}

fn arguments() -> Result<Vec<String>, String> {
    std::env::args_os()
        .skip(1)
        .map(|arg| arg.into_string())
        .collect::<Result<_, _>>()
        .map_err(|arg| format!("{} isn't valid text", arg.display()))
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
        ["help" | "--help" | "-h"] => {
            println!("{USAGE}");
            Ok(())
        }
        ["--version" | "-V"] => {
            println!("axon {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        ["list"] => list(&paths),
        ["new", name, folders @ ..] => new::run(&paths, name, folders),
        ["add-folder", name, folders @ ..] => add_folder::run(&paths, name, folders),
        ["off", name] => switch::off(&paths, name),
        ["off", name, "--handoff"] => switch::off_after_handoff(&paths, name),
        ["on", name] => switch::on(&paths, name),
        ["remove", name] => remove::run(&paths, name),
        ["journal"] => journal::show_all(&paths),
        ["journal", "ask"] => journal::ask(&paths, None),
        ["journal", "ask", name] => journal::ask(&paths, Some(name)),
        ["journal", "add", text] => journal::add(&paths, text),
        ["journal", "every", name, minutes] => journal::every(&paths, name, minutes),
        ["journal", name] => journal::show(&paths, name),
        ["handoff", name] => handoff::run(&paths, name),
        ["nightly", "on"] => nightly::on(&paths, None),
        ["nightly", "on", time] => nightly::on(&paths, Some(time)),
        ["nightly", "off"] => nightly::off(&paths),
        // Only Claude runs these.
        ["handoff-save"] => handoff::save(&paths),
        ["hook", moment] => hook::run(&paths, moment),
        ["manager", "on"] => manager::on(&paths),
        ["manager", "off"] => manager::off(&paths),
        ["install"] => install::run(&paths),
        ["update"] => update::run(),
        _ => Err(USAGE.into()),
    }
}

fn check_installed(paths: &Paths) -> Result<(), String> {
    if paths.axon_dir.is_dir() {
        Ok(())
    } else {
        Err(format!(
            "{} doesn't exist yet. Run `axon install` first",
            paths.axon_dir.display()
        ))
    }
}

fn keep_running(paths: &Paths) -> Result<(), String> {
    check_installed(paths)?;
    let _lock = supervisor::lock(paths)?;
    supervisor::run(paths)
}

fn list(paths: &Paths) -> Result<(), String> {
    check_installed(paths)?;
    let found = project::load_all(paths)?;
    for problem in &found.problems {
        eprintln!("{problem}");
    }
    for p in &found.projects {
        let is_running = process::is_served(&p.dir);
        let state = if !is_running && found.turned_off.contains(&p.name) {
            "off"
        } else if handoff::is_under_way(&p.dir) {
            "handing off"
        } else if is_running {
            "running"
        } else {
            "not running"
        };
        println!("{}  ({})  [{state}]", p.name, p.dir.display());
        for dir in &p.code_dirs {
            println!("  {}", dir.display());
        }
    }
    Ok(())
}
