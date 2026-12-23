//! Whether Claude Code is there and signed in the way Axon needs.

use serde_json::Value;
use std::io::ErrorKind;
use std::process::Command;

#[derive(Debug, PartialEq)]
pub enum SignIn {
    Fine,
    NoClaude,
    SignedOut,
    /// Signed in, but with something that Remote Control doesn't accept.
    NoSubscription,
    /// This version of Claude Code doesn't say.
    Unknown,
}

pub fn sign_in() -> SignIn {
    match Command::new("claude").args(["auth", "status"]).output() {
        Ok(output) => read(&String::from_utf8_lossy(&output.stdout)),
        Err(e) if e.kind() == ErrorKind::NotFound => SignIn::NoClaude,
        Err(_) => SignIn::Unknown,
    }
}

fn read(text: &str) -> SignIn {
    let status: Value = serde_json::from_str(text).unwrap_or_default();
    match (status["loggedIn"].as_bool(), status["authMethod"].as_str()) {
        (Some(false), _) => SignIn::SignedOut,
        (Some(true), Some("claude.ai")) => SignIn::Fine,
        (Some(true), Some(_)) => SignIn::NoSubscription,
        _ => SignIn::Unknown,
    }
}

impl SignIn {
    /// What's wrong and how to fix it, if anything is.
    pub fn problem(&self) -> Option<&'static str> {
        match self {
            SignIn::Fine | SignIn::Unknown => None,
            SignIn::NoClaude => Some(
                "can't find Claude Code. Install it first: https://code.claude.com/docs/en/setup",
            ),
            SignIn::SignedOut => {
                Some("Claude Code isn't signed in. Run `claude`, then type /login")
            }
            SignIn::NoSubscription => Some(
                "Claude Code isn't signed in with a Claude subscription, which Axon needs. Run `claude`, then type /login",
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_claude_says() {
        let on = |method: &str| format!(r#"{{"loggedIn": true, "authMethod": "{method}"}}"#);
        assert_eq!(read(&on("claude.ai")), SignIn::Fine);
        assert_eq!(read(&on("api_key")), SignIn::NoSubscription);
        let off = r#"{"loggedIn": false, "authMethod": "none"}"#;
        assert_eq!(read(off), SignIn::SignedOut);
        for odd in ["", "Logged in as someone", "{}"] {
            assert_eq!(read(odd), SignIn::Unknown);
        }
    }
}
