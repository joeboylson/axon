//! Questions to the user.

use std::io::{IsTerminal, Write};

/// Nobody can answer: this doesn't run in a terminal, and no answer was piped in.
#[derive(Debug, PartialEq)]
pub struct NobodyThere;

/// Whether someone is at the keyboard.
pub fn is_person_there() -> bool {
    std::io::stdin().is_terminal() && std::io::stdout().is_terminal()
}

/// Asks a yes/no question. Enter means `default`, but only for a person. Never
/// takes silence for an answer: a "no" that nobody gave looks like success to a
/// script, or to Claude.
pub fn confirm(question: &str, default: bool) -> Result<bool, NobodyThere> {
    let choices = if default { "[Y/n]" } else { "[y/N]" };
    if !is_person_there() {
        // Someone's typing, but the question would go where they can't see it.
        if std::io::stdin().is_terminal() {
            return Err(NobodyThere);
        }
        let answer = parse(&read_line().unwrap_or_default()).ok_or(NobodyThere)?;
        println!("{question} {}", if answer { "yes" } else { "no" });
        return Ok(answer);
    }
    loop {
        print!("{question} {choices} ");
        let _ = std::io::stdout().flush();
        let line = read_line().ok_or(NobodyThere)?;
        if line.trim().is_empty() {
            return Ok(default);
        }
        match parse(&line) {
            Some(answer) => return Ok(answer),
            None => println!("Please answer y or n."),
        }
    }
}

/// Asks for a line of text. Enter takes the suggestion, and so does silence.
pub fn text(question: &str, suggestion: &str) -> String {
    if !is_person_there() {
        return suggestion.to_string();
    }
    print!("{question} ({suggestion}) ");
    let _ = std::io::stdout().flush();
    let line = read_line().unwrap_or_default();
    match line.trim() {
        "" => suggestion.to_string(),
        text => text.to_string(),
    }
}

/// Nothing at the end of the input.
fn read_line() -> Option<String> {
    let mut line = String::new();
    let length = std::io::stdin().read_line(&mut line).ok()?;
    (length > 0).then_some(line)
}

fn parse(answer: &str) -> Option<bool> {
    match answer.trim().to_lowercase().as_str() {
        "y" | "yes" => Some(true),
        "n" | "no" => Some(false),
        _ => None,
    }
}
