# Axon

Axon keeps a Claude Code session running for each of your projects. It starts `claude remote-control` in every project and restarts any session that stops, so you can always reach every project from the Claude Code web interface.

Axon is a single Rust program. Besides Claude Code, it uses only what comes with your system.

> **Status:** early, but working.

## Install

You need Linux or macOS, and Claude Code.

Claude Code has to be signed in with a Claude subscription (run `claude`, then `/login`), because API keys don't work with Remote Control. If you've never used Remote Control, run `claude remote-control` once in a folder you trust, answer `y` to its question, then stop it with Ctrl+C. Axon can't answer that question for you.

```
curl -fsSL https://github.com/joeboylson/axon/releases/latest/download/install.sh | sh
axon install
```

The first line puts a ready-made `axon` in `~/.local/bin`, or replaces the one you have. If your shell can't find it afterwards, it says what to do.

`axon install` is safe to run again. It:

1. creates `~/.axon`
2. adds rules to `~/.claude/settings.json`. Claude can't edit any `axon.code-workspace` or `axon.settings.json`, because those decide what a session can do. It also can't edit the manager's folder, a project's records or Axon's plugin. Claude has to ask before it changes a project's `CLAUDE.md` or `.claude` folder, and before running `axon new`, `axon add-folder`, `axon remove`, `axon handoff`, `axon nightly`, `axon manager` or `axon journal every`, but not before `axon journal` or saving a handoff note. These rules stop Claude's own tools and ordinary commands. They aren't a lock: a script that Claude runs could still change those files
3. installs the Claude Code plugin that comes with this version, or updates it
4. asks whether to run Axon in the background. If yes, it sets up a service that keeps Axon running after the terminal closes and starts it each time you log in. It uses systemd on Linux and launchd on a Mac, which come with the system
5. if yes, and on Linux only, asks whether to also start Axon when the computer boots, before you log in (`loginctl enable-linger`). Say yes on a computer you use over SSH, or Axon stops when you log out
6. asks whether to keep a [manager session](#the-manager) running

If Axon is already set up to run in the background, it skips the questions and restarts it instead. On Linux, that also starts it if you had stopped it.

While it runs in the background:

| What | On Linux | On a Mac |
| --- | --- | --- |
| see what Axon is doing | `journalctl --user -u axon -f` | `tail -f ~/Library/Logs/axon.log` |
| restart it and every session | `systemctl --user restart axon` | `launchctl kickstart -k gui/$(id -u)/dev.axon.agent` |
| stop it and every session, until you log in again or, if it starts at boot, until the next boot | `systemctl --user stop axon` | `launchctl bootout gui/$(id -u)/dev.axon.agent` |
| start it again after stopping it | `systemctl --user start axon` | `launchctl bootstrap gui/$(id -u) ~/Library/LaunchAgents/dev.axon.agent.plist` |

## Update

```
axon update
```

This gets the newest [release](https://github.com/joeboylson/axon/releases), then runs the new version's `axon install`. If Axon runs in the background, that briefly disconnects your sessions while it restarts. If there's nothing new, it changes nothing. If an update gets interrupted, run `axon install` to finish it. If you run `axon` in a terminal, stop it before you update and start it again after.

## Running it

| Command | What it does |
| --- | --- |
| `axon` | keeps a Claude session running for every project in `~/.axon` |
| `axon list` | shows each project, its code folders, and whether its session is `running`, `off`, `not running` or `handing off`. `running` means its program is open, not that it's connected |
| `axon new <name> <folder>...` | creates a project in `~/.axon` for one or more code folders |
| `axon add-folder <name> <folder>...` | gives a project more code folders |
| `axon off <name>` | stops a project's session and keeps it off, even after a reboot. Offers a [handoff](#handoffs) first, or add `--handoff` to skip the question. Without one, its open conversations come back only if you turn it on again within about 4 hours |
| `axon on <name>` | turns a project back on |
| `axon remove <name>` | shows what's in a project's `~/.axon` folder, then deletes it if you answer `y`. Your code folders are not touched |
| `axon journal [name]` | shows what Claude noted down, for one project or all of them |
| `axon journal ask [name]` | asks running sessions to add a line now, for one project or all of them |
| `axon journal every <name> <minutes>` | sets how often Claude has to add a line in a project, or `0` for never |
| `axon handoff <name>` | swaps a project's conversation for a fresh one that knows where it stopped |
| `axon nightly on [HH:MM]` or `off` | does that every night, at 03:00 if you give no time, for projects with new work |
| `axon manager on` or `off` | keeps a session running for managing Axon by chatting with Claude |
| `axon install` | sets up everything Axon needs, safe to run again |
| `axon update` | gets the newest release from GitHub |
| `axon --version` | shows which version you have |

If you run `axon` in a terminal, stop it with Ctrl+C. Using `kill` on Axon alone leaves its sessions running. Stop those too before you start Axon again. Until then it leaves those projects alone, so that none gets a second session.

Only one Axon runs at a time. A second one stops with a message instead of starting every session twice.

Axon checks `~/.axon` every 2 seconds, so you don't need to restart it when projects change:

- **Add a project** and its session starts by itself, as soon as Claude Code trusts the folder.
- **Turn a project off or remove it** and its session stops. The other sessions keep running.
- **Change a project's code folders** and its session uses them the next time it starts.

Each session's output goes to `~/.axon/<name>/records/axon.log`. When a session stops, Axon restarts it, and Claude brings back the conversations that project had open. That works for about 4 hours, or until you archive them. After that, you get a new one. If a session keeps stopping right after it starts, Axon waits longer between each try, up to 5 minutes.

**Before Axon can start a project, Claude Code has to trust its folder.** Claude Code keeps the folders you trust in `~/.claude.json`, and trusting one also covers the folders inside it. So `axon new` checks whether the new folder is covered. If not, it shows the exact change it would make to `~/.claude.json`, and makes it only if you answer `y`. It changes nothing else in that file. If you answer no, or for a project made by hand, run `claude` once in `~/.axon/<name>` and accept the prompt.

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

- **The folder name is the project name**, and Axon names the Claude session after it and your computer, like `[axon:laptop] site`.
- **Every project folder has an `axon.code-workspace` file.** It is a normal VS Code workspace file, so you can open the project in VS Code too.
- **The session starts in this folder**, not in the code folders. Its `CLAUDE.md` tells Claude to do the work in the code folders.
- **Axon writes `.claude/settings.json`** in this folder before each start. It sets `permissions.additionalDirectories` to the code folders so Claude can work in them. It also adds a rule that makes Claude ask before it runs `axon off`, and leaves every other setting alone.
- **`records` holds what Axon keeps**: `axon.log` (what the sessions print), `journal.log`, `handoffs/`, and `state/`, which Axon uses itself.
- **`axon.settings.json` holds Axon's settings for the project**, if it has any.
- **The folder can hold other files** besides these. `axon remove` deletes those too.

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

- Use full paths everywhere. Axon also understands short ones, since VS Code sometimes writes them.
- If a code folder doesn't exist, Axon says so and starts the session anyway.
- List the project's own `~/.axon/<name>` folder first, with the label `axon config`.
- Every folder outside `~/.axon` is a code folder. You can list as many as you like, but there has to be at least one.
- To add one later, run `axon add-folder <name> <folder>` or edit the file yourself. The command leaves a file with comments alone, since saving it would lose them.
- Axon never gives a session your whole home folder, or any folder that contains it, even if the workspace file lists it.

### The settings file

`axon.settings.json` is optional. Without it, a project uses the defaults.

```json
{
  "sessionEnabled": false
}
```

| Setting | Default | What it does |
| --- | --- | --- |
| `sessionEnabled` | `true` | whether Axon keeps a session running for the project. `axon on` and `axon off` change this for you |
| `journalEveryMinutes` | `30` | how many minutes a session can go without a journal line, idle time included, before Claude has to add one when it finishes a reply. `0` means it's never made to. Nightly restarts skip a project with no new lines, so they may stop for it. `axon journal every` changes this for you |

If Axon can't read the file, or finds a setting it doesn't know, it says so and keeps a session it already runs going, restarting it if it stops. A project without a session doesn't get one until the file is fixed.

## The journal

Claude keeps a journal for each project in `~/.axon/<name>/records/journal.log`: one line of at most 80 characters when it finishes something, you decide something, or it gets stuck.

```
2026-12-22 15:35  fixed the login redirect, tests pass
```

- **New sessions see the last 20 lines**, so they know what happened before.
- **Claude can't skip it for long.** If a session hasn't added a line for 30 minutes when it finishes a reply, it's sent back to add one, up to 3 times. During long jobs it gets reminders.
- **`axon journal ask` wakes idle sessions** and asks them for a line right away. You can ask the manager to do this.

This works through the Claude Code plugin, and only in sessions that Axon starts.

## Handoffs

A long conversation gets slow and costly. `axon handoff <name>` swaps it for a fresh one:

1. Claude checks the real state and saves a note in `~/.axon/<name>/records/handoffs/`. Every open session in the project has to. If one doesn't manage it within 5 minutes, for example because it's busy with a long job, or if you keep using it after its note, nothing is closed.
2. Axon closes the conversation and starts a new one. The project can't be reached for about 3 minutes, because Claude's server holds on to the old connection for that long.
3. The new session reads the note, checks what changed since, and posts "Where we were".
4. After that, it asks to archive the old conversation. Claude Code always asks you for that, so it takes one tap. Until then the old one stays in your list, offline.

Anything a session runs in the background stops when it closes.

**Every night:** `axon nightly on 03:00` does this for every project that has new journal lines since its last handoff. If the computer is asleep at that time, it still happens up to an hour later. If you turn it on just after the time you set, it starts the next night. `axon nightly off` stops it, and it's off unless you turn it on.

## The manager

The manager is an optional session for managing Axon by chatting, for example from your phone: "what's running?", "turn off site", "add a project for this folder". Turn it on with `axon manager on`. It shows up as `[axon:<your computer>] manager`.

- It runs in `~/.axon/manager/`, has no code folders, and is told to leave project work to the project's own session. That's an instruction, not a lock.
- It can list projects and turn them on or off by itself. It needs your OK to add or remove a project, add a folder, do a handoff, or change nightly restarts, how often the journal needs a line, or the manager itself.
- Its instructions are in `~/.axon/manager/CLAUDE.md`. Axon replaces that file on every update, and gives the manager the current version each time its session starts.
- `manager` can't be used as a project name, and neither can `ask`.

Its setting is in `~/.axon/axon.settings.json`, which holds settings that aren't about one project:

| Setting | Default | What it does |
| --- | --- | --- |
| `managerSessionEnabled` | `false` | whether Axon keeps the manager session running. `axon manager on` and `axon manager off` change this for you |
| `nightlyRestartEnabled` | `false` | whether projects with new work get a [handoff](#handoffs) every night. When it's off, Axon never restarts a session on a schedule |
| `nightlyRestartTime` | `"03:00"` | when, in your local time. Use 24 hours and two digits, like `03:00` or `23:30` |

## Claude Code plugin

This repo is also a Claude Code plugin, and `axon install` installs it. It has the hooks (small programs Claude Code runs at set moments) that keep the [journal](#the-journal) going, and a skill that creates new projects by running `axon new`. Start it with `/axon:new-project`, or ask for a "new axon project".

## Uninstall

1. If Axon runs in the background, turn that off first. On Linux:

   ```
   systemctl --user disable --now axon
   rm ~/.config/systemd/user/axon.service
   ```

   On a Mac:

   ```
   launchctl bootout gui/$(id -u)/dev.axon.agent
   rm ~/Library/LaunchAgents/dev.axon.agent.plist
   rm ~/Library/Logs/axon.log
   ```

2. Remove the plugin and the program:

   ```
   claude plugin marketplace remove axon
   rm "$(command -v axon)"
   rm -r ~/.local/share/axon
   ```

3. In `~/.claude/settings.json`, delete the rules that mention `axon` from `permissions`.
4. If you chose to start Axon at boot on Linux and nothing else needs it, run `loginctl disable-linger`.
5. Delete `~/.axon` if you don't want your project setups any more. Your code folders aren't in there. Claude Code still trusts the folders you said yes to. To undo that, close Claude Code and delete the entries for `~/.axon/...` under `projects` in `~/.claude.json`.

## Working on Axon

From a clone of this repo:

1. Before the first `axon install`, tell Claude Code to use the plugin from this folder:

   ```
   claude plugin marketplace add "$PWD"
   ```

2. Install and run your local version. This needs [Rust](https://rustup.rs) 1.89 or newer:

   ```
   cargo install --path . && axon install
   ```

`axon update` replaces your local program with the newest release, but the plugin still comes from this folder. To switch that too, run `claude plugin marketplace remove axon`, then `axon install`.

### Releasing

Nobody gets a change until it's in a release. To make one:

1. Raise `version` in `Cargo.toml` and `.claude-plugin/plugin.json`, run `cargo build`, then commit and push.
2. Once the tests pass on `master`, push a tag with the same version:

   ```
   git tag v0.15.0 && git push origin v0.15.0
   ```

GitHub then builds Axon for Linux and macOS, on Intel and ARM, and publishes it.

## Repo layout

```
.claude-plugin/
  plugin.json        plugin name, description and version
  marketplace.json   lets Claude Code install the plugin from this repo
hooks/
  hooks.json         when Claude Code runs `axon hook`
skills/
  new-project/
    SKILL.md         creates a new project in ~/.axon
templates/
  project-CLAUDE.md  the CLAUDE.md that `axon new` writes into each project
  manager-CLAUDE.md  the CLAUDE.md for the manager session
  handoff-*.md       what Claude is told when it writes or picks up a handoff
src/                 each file starts with what it does
tests/
  hook.rs            runs the real program the way Claude Code does
  supervisor.rs      runs the real Axon with a stand-in for Claude
  download.sh        tries install.sh and `axon update` with a pretend release
  mac-service.sh     tries the background service on a Mac, only on GitHub
install.sh           downloads the newest release
.github/workflows/   runs the checks and builds releases, on Linux and macOS
```
