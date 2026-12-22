# Axon

Axon keeps a Claude Code session running for each of your projects. It starts `claude remote-control` in every project and restarts any session that stops, so you can always reach every project from the Claude Code web interface.

Axon is a single Rust program and needs no other apps.

> **Status:** early, but working. Axon reads projects, keeps their sessions running, and can run in the background.

## Install

```
cargo install --path ~/@/1_Projects/axon
axon setup
```

`axon setup` is safe to run again. It:

1. creates `~/.axon`
2. adds `Edit(~/.axon/**)` to `permissions.allow` in `~/.claude/settings.json`, so sessions can edit their own project folders without asking
3. installs the Claude Code plugin from this repo
4. asks whether to run Axon in the background. If yes, it sets up a systemd user service (part of Linux) that keeps Axon running after the terminal closes and starts it each time you log in
5. if yes, asks whether to also start Axon when the computer boots, before you log in (`loginctl enable-linger`)

While it runs in the background:

```
journalctl --user -u axon -f        see what Axon is doing
systemctl --user restart axon       restart it, for example after an update
systemctl --user stop axon          stop it and every session
```

After `cargo install` puts a new version in place, run `axon setup` again or `systemctl --user restart axon` so the background copy uses it.

## Running it

```
axon                           keep a Claude session running for every project in ~/.axon
axon list                      show each project and the code folders its session works in
axon new <name> <folder>...    create a project in ~/.axon for one or more code folders
axon setup                     one-time setup
```

Only one Axon runs at a time. A second one stops with a message instead of starting every session twice.

Axon checks `~/.axon` every 2 seconds, so you don't need to restart it when projects change:

- **Add a project** and its session starts by itself, as soon as Claude Code trusts the folder.
- **Delete a project's folder** and its session stops. The other sessions keep running.
- **Change a project's code folders** and its session uses them the next time it starts.

Each session's output goes to `~/.axon/<name>/logs/axon.log`. When a session stops, Axon restarts it and picks the last conversation back up. If a session keeps stopping right after it starts, Axon waits longer between each try, up to 5 minutes.

**Before Axon can start a project, Claude Code has to trust its folder.** Claude Code saves trust one folder at a time in `~/.claude.json`, and trusting `~/.axon` doesn't cover the folders inside it. So `axon new` checks the new folder, shows the exact change it would make to `~/.claude.json`, and makes it only if you answer `y`. It changes nothing else in that file. If you answer no, or for a project made by hand, run `claude` once in `~/.axon/<name>` and accept the prompt.

## How projects work

Each project is a folder inside `~/.axon`:

```
~/.axon/
  axon/
    axon.code-workspace
    CLAUDE.md
  site/
    axon.code-workspace
    CLAUDE.md
```

- **The folder name is the project name**, and Axon gives the Claude session the same name.
- **Every project folder has an `axon.code-workspace` file.** It is a normal VS Code workspace file, so you can open the project in VS Code too.
- **The session starts in this folder**, not in the code folders. Its `CLAUDE.md` tells Claude to do the work in the code folders.
- **Axon writes `.claude/settings.json`** in this folder before each start. It sets `permissions.additionalDirectories` to the code folders so Claude can work in them, and leaves every other setting alone.
- **The folder can hold other files** besides these.

### The workspace file

```json
{
  "folders": [
    { "name": "axon config", "path": "/home/you/.axon/site" },
    { "path": "/home/you/code/site" },
    { "path": "/home/you/code/site-api" }
  ],
  "settings": {}
}
```

- Use full paths everywhere.
- List the project's own `~/.axon/<name>` folder first, with the label `axon config`.
- Every folder outside `~/.axon` is a code folder. You can list as many as you like.

## Claude Code plugin

This repo is also a Claude Code plugin, and `axon setup` installs it. Its skill creates new projects by running `axon new`. Start it with `/axon:new-project`, or ask for a "new axon project".

## Repo layout

```
.claude-plugin/
  plugin.json        plugin name, description and version
  marketplace.json   lets Claude Code install the plugin from this repo
skills/
  new-project/
    SKILL.md         creates a new project in ~/.axon
templates/
  project-CLAUDE.md  the CLAUDE.md that `axon new` writes into each project
src/
  main.rs            reads the command and runs it
  paths.rs           every file and folder outside the repo that Axon touches
  project.rs         reads the projects in ~/.axon
  supervisor.rs      `axon`: keeps the sessions matched to ~/.axon and restarts any that stop
  new.rs             `axon new`
  setup.rs           `axon setup`
  service.rs         runs Axon in the background with systemd
  prompt.rs          yes/no questions
  settings.rs        the two Claude settings Axon manages
  trust.rs           marks a new project trusted in ~/.claude.json
  json_file.rs       careful edits to JSON files Claude Code also uses
```
