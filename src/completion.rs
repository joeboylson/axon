//! `axon completion`: scripts that complete commands and names with Tab. They ask
//! `axon` itself, so they never go out of date.

use crate::cli::COMMANDS;
use crate::paths::Paths;
use crate::project;

const BASH: &str = r#"_axon() {
  local word="${COMP_WORDS[COMP_CWORD]}"
  if [ "$COMP_CWORD" -gt 1 ]; then
    case "${COMP_WORDS[1]}" in new | add-folder) COMPREPLY=($(compgen -d -- "$word")); return ;; esac
  fi
  COMPREPLY=($(compgen -W "$(axon completion words "${COMP_WORDS[@]:1:COMP_CWORD-1}")" -- "$word"))
}
complete -F _axon axon"#;

const ZSH: &str = r#"_axon() {
  local -a words_here
  words_here=(${(f)"$(axon completion words "${(@)words[2,CURRENT-1]}")"})
  if (( CURRENT > 2 )) && [[ "$words[2]" == (new|add-folder) ]]; then _files -/; fi
  compadd -a words_here
}
(( $+functions[compdef] )) || { autoload -Uz compinit && compinit }
compdef _axon axon"#;

const FISH: &str = r#"complete -c axon -f -a '(axon completion words (commandline -opc)[2..])'
complete -c axon -n '__fish_seen_subcommand_from new add-folder' -F"#;

pub fn script(shell: &str) -> Option<&'static str> {
    match shell {
        "bash" => Some(BASH),
        "zsh" => Some(ZSH),
        "fish" => Some(FISH),
        _ => None,
    }
}

/// What can come after `before`, one per line.
pub fn words(paths: &Paths, before: &[&str]) -> String {
    let names = || project::names(paths);
    let fixed = |words: &[&str]| words.iter().map(|word| word.to_string()).collect();
    let words: Vec<String> = match before {
        [] => COMMANDS.iter().map(|c| c.name.to_string()).collect(),
        ["journal"] => [fixed(&["ask", "every"]), names()].concat(),
        ["journal", "ask" | "every"] => names(),
        ["nightly" | "manager"] => fixed(&["on", "off"]),
        ["completion"] => fixed(&["bash", "zsh", "fish"]),
        ["off", _] => fixed(&["--handoff", "--no-handoff"]),
        [
            "list" | "open" | "on" | "trust" | "off" | "add-folder" | "remove" | "handoff"
            | "restart" | "logs",
        ] => names(),
        _ => Vec::new(),
    };
    words.join("\n")
}
