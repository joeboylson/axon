//! Reads the command and runs it.

mod add_folder;
mod claude;
mod cli;
mod command;
mod completion;
mod control;
mod doctor;
mod handoff;
mod hook;
mod install;
mod journal;
mod json_file;
mod link;
mod list;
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
mod uninstall;
mod update;

use paths::Paths;
use std::process::ExitCode;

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
    let paths = &Paths::from_env()?;
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        [] if control::is_old_service() => return keep_running(paths),
        [] => return installed(paths).and_then(list::home),
        ["help" | "--help" | "-h"] => {
            println!("{}", cli::help());
            return Ok(());
        }
        ["--version" | "-V" | "version"] => {
            println!("axon {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        // Only the background service, Claude and shells run these.
        ["run"] => return keep_running(paths),
        ["journal", "add", text] => return journal::add(paths, text),
        ["handoff-save"] => return handoff::save(paths),
        ["hook", moment] => return hook::run(paths, moment),
        ["completion", "words", before @ ..] => {
            println!("{}", completion::words(paths, before));
            return Ok(());
        }
        _ => {}
    }

    let (word, args) = match args.as_slice() {
        ["help", word] => (*word, &["--help"][..]),
        [word, rest @ ..] => (*word, rest),
        [] => unreachable!("handled above"),
    };
    let command = cli::find(cli::real_name(word)).ok_or_else(|| cli::unknown(word))?;
    if args.iter().any(|arg| ["--help", "-h"].contains(arg)) {
        println!("{}", command.help());
        return Ok(());
    }
    if !["install", "uninstall", "update", "doctor", "completion"].contains(&command.name) {
        installed(paths)?;
    }
    match (command.name, args) {
        ("list", []) => list::all(paths),
        ("list", [name]) => list::one(paths, name),
        ("new", args) if !args.iter().any(|arg| arg.starts_with('-')) => new::run(paths, args),
        ("open", [name]) => link::open(paths, name),
        ("on", [name]) => switch::on(paths, name),
        ("trust", [name]) => switch::trust_project(paths, name),
        ("off", [name]) => switch::off(paths, name, None),
        ("off", [name, "--handoff"]) => switch::off(paths, name, Some(true)),
        ("off", [name, "--no-handoff"]) => switch::off(paths, name, Some(false)),
        ("add-folder", [name, folders @ ..]) if !folders.is_empty() => {
            add_folder::run(paths, name, folders)
        }
        ("remove", [name]) => remove::run(paths, name, false),
        ("remove", [name, "--yes"]) => remove::run(paths, name, true),
        ("handoff", [name]) => handoff::run(paths, name),
        ("nightly", ["on"]) => nightly::on(paths, None),
        ("nightly", ["on", time]) => nightly::on(paths, Some(time)),
        ("nightly", ["off"]) => nightly::off(paths),
        ("journal", []) => journal::show_all(paths),
        ("journal", ["ask"]) => journal::ask(paths, None),
        ("journal", ["ask", name]) => journal::ask(paths, Some(name)),
        ("journal", ["every", name, minutes]) => journal::every(paths, name, minutes),
        ("journal", [name]) => journal::show(paths, name),
        ("start", []) => control::start(paths),
        ("stop", []) => control::stop(paths),
        ("restart", []) => control::restart(paths),
        ("restart", [name]) => control::restart_project(paths, name),
        ("logs", []) => control::logs(paths, None, false),
        ("logs", ["-f"]) => control::logs(paths, None, true),
        ("logs", [name, "-f"] | ["-f", name]) => control::logs(paths, Some(name), true),
        ("logs", [name]) => control::logs(paths, Some(name), false),
        ("manager", ["on"]) => manager::on(paths),
        ("manager", ["off"]) => manager::off(paths),
        ("install", []) => install::run(paths, false),
        ("install", ["--verbose"]) => install::run(paths, true),
        ("update", []) => update::run(),
        ("doctor", []) => doctor::run(paths),
        ("uninstall", []) => uninstall::run(paths, false),
        ("uninstall", ["--yes"]) => uninstall::run(paths, true),
        ("completion", [shell]) if completion::script(shell).is_some() => {
            println!("{}", completion::script(shell).unwrap_or_default());
            Ok(())
        }
        _ => Err(command.wrong_use(paths, args)),
    }
}

fn installed(paths: &Paths) -> Result<&Paths, String> {
    if paths.axon_dir.is_dir() {
        Ok(paths)
    } else {
        Err("Axon isn't set up yet. To do that: axon install".into())
    }
}

fn keep_running(paths: &Paths) -> Result<(), String> {
    installed(paths)?;
    let _lock = supervisor::lock(paths)?;
    supervisor::run(paths)
}
