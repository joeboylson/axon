//! What `axon` can do, and the help and error texts about it.

use crate::paths::Paths;
use crate::project;

pub struct Command {
    pub name: &'static str,
    group: &'static str,
    about: &'static str,
    usage: &'static [&'static str],
    /// Shown by `axon <command> --help`, under the usage.
    more: &'static str,
}

const PROJECTS: &str = "Projects";
const CONVERSATIONS: &str = "Conversations";
const AXON: &str = "Axon itself";
const SETUP: &str = "Setup";

pub const COMMANDS: [Command; 22] = [
    Command {
        name: "list",
        group: PROJECTS,
        about: "show your projects and how they're doing",
        usage: &["axon list [project]"],
        more: "Plain `axon` does the same.",
    },
    Command {
        name: "new",
        group: PROJECTS,
        about: "add a project",
        usage: &["axon new [name] [folder]..."],
        more: "Without a folder, it uses the one you're in. Without a name, it suggests one.

Examples:
  axon new
  axon new site ~/code/site ~/code/api",
    },
    Command {
        name: "open",
        group: PROJECTS,
        about: "open a project's session in your browser",
        usage: &["axon open <project>"],
        more: "It prints the link too, so you can open it somewhere else.",
    },
    Command {
        name: "on",
        group: PROJECTS,
        about: "turn a project on",
        usage: &["axon on <project>"],
        more: "If Claude Code doesn't trust the project's folder yet, this asks you.",
    },
    Command {
        name: "off",
        group: PROJECTS,
        about: "turn a project off, and keep it off",
        usage: &["axon off <project> [--handoff | --no-handoff]"],
        more: "It asks whether to save a handoff note first, unless you say which. With a
note, the next conversation knows where you stopped.",
    },
    Command {
        name: "trust",
        group: PROJECTS,
        about: "let Claude Code work in a project's folder",
        usage: &["axon trust <project>"],
        more: "It asks first. If Claude runs this, Claude Code asks you before that.",
    },
    Command {
        name: "add-folder",
        group: PROJECTS,
        about: "give a project more code folders",
        usage: &["axon add-folder <project> <folder>..."],
        more: "Example:
  axon add-folder site ~/code/api",
    },
    Command {
        name: "remove",
        group: PROJECTS,
        about: "delete a project, but not its code",
        usage: &["axon remove <project> [--yes]"],
        more: "It shows what it deletes and asks first, unless you add --yes.",
    },
    Command {
        name: "handoff",
        group: CONVERSATIONS,
        about: "start a fresh conversation that knows where the old one stopped",
        usage: &["axon handoff <project>"],
        more: "This takes 4 to 9 minutes.",
    },
    Command {
        name: "nightly",
        group: CONVERSATIONS,
        about: "do that every night",
        usage: &["axon nightly on [HH:MM]", "axon nightly off"],
        more: "Only projects with new journal lines get one. The time is 03:00 unless you
give another.",
    },
    Command {
        name: "journal",
        group: CONVERSATIONS,
        about: "see what Claude noted down",
        usage: &[
            "axon journal [project]",
            "axon journal ask [project]",
            "axon journal every <project> <minutes>",
        ],
        more: "`ask` has running sessions add a line now. `every` sets how often Claude has
to add one, where 0 means never.",
    },
    Command {
        name: "start",
        group: AXON,
        about: "start Axon in the background",
        usage: &["axon start"],
        more: "This sets up the background service if there isn't one yet.",
    },
    Command {
        name: "stop",
        group: AXON,
        about: "stop Axon and every session",
        usage: &["axon stop"],
        more: "It starts again the next time you log in. To stop one project, use `axon off`.",
    },
    Command {
        name: "restart",
        group: AXON,
        about: "restart one project, or everything",
        usage: &["axon restart [project]"],
        more: "Open conversations come back.",
    },
    Command {
        name: "logs",
        group: AXON,
        about: "see what Axon or a project's session printed",
        usage: &["axon logs [project] [-f]"],
        more: "-f keeps showing new lines until you press Ctrl+C.",
    },
    Command {
        name: "run",
        group: AXON,
        about: "keep the sessions running in this terminal",
        usage: &["axon run"],
        more: "It runs until you press Ctrl+C. The background service uses this too.",
    },
    Command {
        name: "manager",
        group: AXON,
        about: "manage Axon by chatting with Claude",
        usage: &["axon manager on", "axon manager off"],
        more: "This keeps an extra session running, which you can also use from your phone.",
    },
    Command {
        name: "install",
        group: SETUP,
        about: "set Axon up, or repair it",
        usage: &["axon install [--verbose]"],
        more: "It's safe to run again. --verbose lists the safety rules it adds for Claude.",
    },
    Command {
        name: "update",
        group: SETUP,
        about: "get the newest version",
        usage: &["axon update"],
        more: "This restarts Axon, so your sessions disconnect for a moment.",
    },
    Command {
        name: "doctor",
        group: SETUP,
        about: "find out what's wrong",
        usage: &["axon doctor"],
        more: "It changes nothing.",
    },
    Command {
        name: "uninstall",
        group: SETUP,
        about: "remove Axon, but keep your projects",
        usage: &["axon uninstall [--yes]"],
        more: "It shows what it removes and asks first, unless you add --yes.",
    },
    Command {
        name: "completion",
        group: SETUP,
        about: "complete commands and names with Tab",
        usage: &["axon completion bash | zsh | fish"],
        more: "Add the line for your shell to its profile:
  bash:  eval \"$(axon completion bash)\"
  zsh:   eval \"$(axon completion zsh)\"
  fish:  axon completion fish | source",
    },
];

/// Other words that mean the same, and only show something.
pub fn real_name(word: &str) -> &str {
    match word {
        "ls" | "status" => "list",
        _ => word,
    }
}

/// Words from other tools. They're suggested instead of accepted, so there's one
/// way to say each thing, and one permission rule for it.
fn meaning(word: &str) -> Option<&'static str> {
    Some(match word {
        "ps" | "projects" | "sessions" => "list",
        "add" | "create" | "init" => "new",
        "delete" | "rm" => "remove",
        "enable" => "on",
        "disable" => "off",
        "up" => "start",
        "down" => "stop",
        "log" => "logs",
        "upgrade" => "update",
        "setup" => "install",
        "link" | "url" => "open",
        _ => return None,
    })
}

pub fn find(name: &str) -> Option<&'static Command> {
    COMMANDS.iter().find(|command| command.name == name)
}

pub fn help() -> String {
    let mut text = "Axon keeps a Claude session running for each of your projects.

  axon              show your projects
  axon new          add the project in the folder you're in
  axon open site    open a project's session
"
    .to_string();
    let mut group = "";
    for command in &COMMANDS {
        if command.group != group {
            group = command.group;
            text += &format!("\n{group}\n");
        }
        text += &format!("  {:<12}{}\n", command.name, command.about);
    }
    text + "\nMore about one: axon <command> --help"
}

impl Command {
    pub fn help(&self) -> String {
        let mut about = self.about.to_string();
        about[..1].make_ascii_uppercase();
        format!("{about}.\n\n{}\n\n{}", self.usage_lines(), self.more)
    }

    fn usage_lines(&self) -> String {
        format!("  {}", self.usage.join("\n  "))
    }

    /// What to say when the arguments don't fit.
    pub fn wrong_use(&self, paths: &Paths, args: &[&str]) -> String {
        let has_name = args.iter().any(|arg| !arg.starts_with('-'));
        let problem = if self.usage[0].contains("<project>") && !has_name {
            format!("which project? {}", project::known_names(paths))
        } else if args.is_empty() {
            format!("`axon {}` needs a bit more", self.name)
        } else {
            format!(
                "`axon {} {}` isn't something I know",
                self.name,
                args.join(" ")
            )
        };
        format!("{problem}\n{}", self.usage_lines())
    }
}

pub fn unknown(word: &str) -> String {
    let names = COMMANDS.iter().map(|command| command.name);
    let guess = meaning(word).or_else(|| closest(word, names));
    let hint = guess.map_or(String::new(), |name| {
        format!(" Did you mean `axon {name}`?")
    });
    format!("there's no command \"{word}\".{hint}\nSee them all: axon --help")
}

/// The most similar name, if one is close enough to be a typing mistake.
pub fn closest<'a>(word: &str, names: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let most = (word.chars().count() / 2).min(2);
    names
        .map(|name| (distance(word, name), name))
        .filter(|(distance, _)| *distance <= most)
        .min_by_key(|(distance, _)| *distance)
        .map(|(_, name)| name)
}

/// How many letters to add, drop, change or swap to get from one to the other.
fn distance(from: &str, to: &str) -> usize {
    let (from, to): (Vec<char>, Vec<char>) = (from.chars().collect(), to.chars().collect());
    let mut rows = vec![vec![0; to.len() + 1]; from.len() + 1];
    for i in 0..=from.len() {
        for j in 0..=to.len() {
            rows[i][j] = if i == 0 || j == 0 {
                i + j
            } else {
                let change = usize::from(from[i - 1] != to[j - 1]);
                let mut best = (rows[i - 1][j] + 1)
                    .min(rows[i][j - 1] + 1)
                    .min(rows[i - 1][j - 1] + change);
                if i > 1 && j > 1 && from[i - 1] == to[j - 2] && from[i - 2] == to[j - 1] {
                    best = best.min(rows[i - 2][j - 2] + 1);
                }
                best
            };
        }
    }
    rows[from.len()][to.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guesses_typing_mistakes_and_other_tools_words() {
        let guess = |word| unknown(word);
        assert!(guess("lsit").contains("`axon list`"));
        assert!(guess("reemove").contains("`axon remove`"));
        assert!(guess("rm").contains("`axon remove`"));
        assert!(guess("up").contains("`axon start`"));
        assert!(!guess("banana").contains("Did you mean"));
        assert!(!guess("x").contains("Did you mean"));
        let names = ["site", "shop"];
        assert_eq!(closest("stie", names.into_iter()), Some("site"));
        assert_eq!(closest("blog", names.into_iter()), None);
    }

    #[test]
    fn help_fits_a_screen_and_covers_everything() {
        let text = help();
        assert!(text.lines().count() <= 40 && text.lines().all(|l| l.chars().count() <= 80));
        for command in &COMMANDS {
            assert!(text.contains(command.name));
            assert!(command.help().contains(&format!("axon {}", command.name)));
            assert!(command.help().lines().all(|l| l.chars().count() <= 80));
        }
    }
}
