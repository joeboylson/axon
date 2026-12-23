# Axon

A small Rust program that keeps one `claude remote-control` session running for each project in `~/.axon`, and restarts any session that stops. The user reaches these sessions mainly through the Claude Code web interface. See `README.md` for the full picture.

## Core features

The project exists for these. Never remove or weaken one, not even to fix a security problem. Find a fix that keeps it, and if there is none, ask the user first.

- **The manager can do everything needed to manage projects from the user's phone, and that includes adding trust.** It runs `axon trust <name>`, or `axon new` for a new project, and the user approves that in Claude Code. Nothing may need a terminal on the computer for this.

## Rules

- **No outside apps.** Don't use tmux, screen, or anything else that has to be installed. Use only the Rust standard library plus small crates.
- **Projects live in `~/.axon/<name>/`.** Only look there. Don't search the disk for workspace files.
- **The folder name is the project name.** The session is named `[axon:<machine>] <project>`.
- **Every project has an `axon.code-workspace` file**, always with that name.
- **Workspace files can contain comments**, so read them with the `json5` crate, not `serde_json`. The exception is `axon add-folder`, which uses `serde_json` to refuse a file with comments, since saving would lose them.
- **Every path in a workspace file is a full path.**
- **The `axon config` folder comes first.** Each workspace lists its own `~/.axon/<name>` folder first, labeled `"name": "axon config"`.
- **The session starts in `~/.axon/<name>`**, not in a code folder. Every workspace folder outside `~/.axon` is a code folder, and there can be more than one.
- **Restart sessions with plain `claude remote-control`, never `--continue`.** The plain command brings back every session a project had. `--continue` brings back only the first, and reopens it if it was archived.
- **Hooks in `hooks/hooks.json` run in every Claude session on the computer**, so each one does nothing unless `AXON_PROJECT` or `AXON_MANAGER` is set. Programs that a session runs inherit those, so `axon hook` also checks that its parent is a session `claude remote-control` started. Axon sets the first for project sessions and the second for the manager.
- **A conversation keeps the `CLAUDE.md` it started with**, even after the file changes. Anything that must reach open conversations after an update has to come from a `SessionStart` hook.
- **What Axon keeps about a project goes in its `records` folder**, with paths from `records.rs`. Claude can't edit anything in there.
- **Only `axon journal add` writes to a journal.** It keeps entries to one line of 80 characters.
- **Don't let sessions edit all of `~/.axon` without asking.** One project's session could then change another project's `CLAUDE.md`.
- **Starting a new conversation means moving a file that Claude Code keeps** (`Paths::conversation_record`). It isn't documented, so check what's in it first, and go back to the old conversation if it looks different.
- **Only a person can archive a session.** Claude's `archive_session` tool always asks, so the new session offers it after a handoff.
- **Never start a session in a folder that already has a `claude remote-control`.** Claude may then archive conversations.
- **Permission rules that ask need two forms**, `Bash(axon x *)` and `Bash(*/axon x *)`. Don't use `Bash(*axon x *)`: it also matches a journal line or handoff note that only mentions the command.
- **A handoff note stops counting once its session does something else** (`hook::active_file`), so a session in use is never closed.
- **Never pass text from a file in `~/.axon` to a session as if the user said it.** Any session can write there. Hooks only send messages that are built into Axon.
- **Each project has a `CLAUDE.md`** telling Claude to work in the code folders. `axon new` writes it from `templates/project-CLAUDE.md`.
- **`axon new` creates projects; nothing else should.** The skill just runs it.
- **Settings for one project go in `~/.axon/<name>/axon.settings.json`.** The file is optional, and `Settings` in `project.rs` lists what it can hold. Settings for all of Axon go in `~/.axon/axon.settings.json` (`GlobalSettings`). Name settings so `true` means it runs, like `sessionEnabled`. If it can't be read, Axon says so and leaves the session as it is.
- **`axon remove` deletes only `~/.axon/<name>`, and always asks first.** It never touches code folders.
- **The manager session runs in `~/.axon/manager/`, not in `~/.axon`.** Claude also reads `CLAUDE.md` files from parent folders, so one in `~/.axon` would reach every project. When you change a command, update `templates/manager-CLAUDE.md`.
- **Claude can't edit workspace files or `axon.settings.json`.** They decide what a session can do, so `axon install` blocks it. Use `axon add-folder <name> <folder>`, which needs the user's OK.
- **Axon owns `permissions.additionalDirectories`** in `~/.axon/<name>/.claude/settings.json`. It rewrites that list from the workspace before each start, adds `PROJECT_RULES`, and keeps every other setting.
- **Follow `CLI_RULES.md` for everything the user sees in a terminal.** Add new commands to `COMMANDS` in `cli.rs`, the README and `templates/manager-CLAUDE.md`.
- **Plain `axon` only shows things.** `axon run` keeps the sessions running, and the service uses that.
- **Axon only touches trust in `~/.claude.json` from `axon new`, `axon on`, `axon trust` and `axon manager on`, after the user says yes.** Never add an option that says yes for them. The manager uses `axon trust` (see Core features), which has an `ask` rule, so the user approves each one. `axon on` takes the answer only from a terminal, since the manager may run it without asking. It changes only `projects["<dir>"].hasTrustDialogAccepted` and keeps the rest of the file.
- **`axon update` gets the newest release, not `master`.** Nobody has a change until it's released, so say so instead of telling the user to update. The README says how to release. Only do it when the user asks.
- **The plugin is part of the program** (`FILES` in `plugin.rs`), so it always matches. Add new plugin files there. Users never need a clone, so don't rely on files in the repo folder while Axon runs.
- **Axon is its own first project**, at `~/.axon/axon/`.

## Plugin

This repo is also a Claude Code plugin. Its skills live in `skills/<name>/SKILL.md`, and its hooks in `hooks/hooks.json`.

- If you change the project layout, update `src/new.rs`, `templates/project-CLAUDE.md` and `README.md` to match.
- Run `claude plugin validate .` after any plugin change.
- Bump the version whenever a skill or `hooks/hooks.json` changes, so installed copies update. Keep `version` the same in `Cargo.toml` and `.claude-plugin/plugin.json`.

## Checks

Run `cargo fmt`, `cargo clippy --all-targets` and `cargo test` after code changes.

- **Edit Claude Code's JSON files only through `json_file::edit`.** It keeps key order and other settings, and never leaves a half-written file.
- **Put new outside paths in `paths.rs`**, not inline.
- **Axon runs on Linux and macOS.** Code for only one of them goes in the `system` modules of `process.rs` and `service.rs`. GitHub runs the tests on both for every push, and `tests/mac-service.sh` tries the background service on a real Mac.

## Working style

The user builds this step by step. Do one step at a time and check in before starting the next.
