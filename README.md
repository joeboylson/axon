# Axon

Axon keeps a Claude Code session running for each of your projects. It starts `claude remote-control` in every project and restarts any session that stops, so you can always reach every project from the Claude Code web interface.

Axon is a single Rust program. Besides Claude Code, it uses only what comes with your system.

> **Status:** early, but working.

## Install

You need Linux or macOS, and Claude Code signed in with a Claude subscription (run `claude`, then `/login`). API keys don't work with Remote Control, which Axon uses.

```
curl -fsSL https://github.com/joeboylson/axon/releases/latest/download/install.sh | sh
```

This puts `axon` in `~/.local/bin`, or replaces the one you have, and then sets it up. It asks before it changes your shell's profile.

If you've never used Remote Control, run `claude remote-control` once in a folder you trust, answer `y` to its question, then stop it with Ctrl+C. Axon can't answer that question for you.

## First steps

```
cd ~/code/site
axon new
```

Axon suggests a name, asks whether Claude Code may work there, and gives you a link to the new session. On your phone, look for `[axon:<your computer>] site` in the Claude app.

After that, `axon` shows how your projects are doing. If something's wrong, it says which command fixes it:

```
$ axon
Axon is running in the background

api   off          run: axon on api
shop  needs trust  run: axon trust shop
site  running      ~/code/site
```

| State | What it means |
| --- | --- |
| `running` | the session's program is open. It may still be offline |
| `starting` | Axon is about to start it |
| `no conversation` | it runs, but every conversation in it was closed or archived |
| `handing off` | it's doing a [handoff](#handoffs) |
| `turning off` | its session is closing |
| `off` | you turned it off |
| `needs trust` | you haven't let Claude Code work in its folder yet |
| `failing` | it doesn't start. Axon keeps trying, and waits longer between each try, up to 5 minutes |
| `not running` | Axon itself isn't running |

## Commands

`axon --help` lists them all, and `axon <command> --help` explains one.

| Command | What it does |
| --- | --- |
| `axon` or `axon list` | shows your projects and how they're doing |
| `axon list <name>` | shows more about one: its link, its folders, and why it fails |
| `axon new [name] [folder]...` | adds a project for the folder you're in, or for the ones you name |
| `axon open <name>` | opens a project's session in your browser, and prints the link |
| `axon on <name>` | turns a project on |
| `axon trust <name>` | lets Claude Code work in a project's folder, after asking you |
| `axon off <name>` | turns a project off, even after a reboot. It asks whether to save a [handoff](#handoffs) note first, unless you add `--handoff` or `--no-handoff`. Without a note, its conversations come back only if you turn it on again within about 4 hours |
| `axon add-folder <name> <folder>...` | gives a project more code folders |
| `axon remove <name>` | shows what's in a project's `~/.axon` folder, then deletes it if you say yes, or right away with `--yes`. Your code folders are not touched |
| `axon handoff <name>` | swaps a project's conversation for a fresh one that knows where it stopped |
| `axon nightly on [HH:MM]` or `off` | does that every night, at 03:00 if you give no time, for projects with new work |
| `axon journal [name]` | shows what Claude noted down, for one project or all of them |
| `axon journal ask [name]` | asks running sessions to add a line now |
| `axon journal every <name> <minutes>` | sets how often Claude has to add a line in a project, or `0` for never |
| `axon start` | starts Axon in the background, and each time you log in |
| `axon stop` | stops Axon and every session, until you log in again or, if it starts at boot, until the next boot |
| `axon restart [name]` | restarts one project's session, or Axon and every session |
| `axon logs [name]` | shows what Axon did, or what a project's session printed. Add `-f` to keep watching |
| `axon manager on` or `off` | keeps a session running for managing Axon by chatting with Claude |
| `axon install` | sets Axon up, or repairs it |
| `axon update` | gets the newest [release](https://github.com/joeboylson/axon/releases) and restarts Axon. Your sessions disconnect for a moment |
| `axon doctor` | looks for everything that can keep sessions from working, and says how to fix it |
| `axon uninstall` | removes Axon, but keeps your projects |
| `axon completion bash`, `zsh` or `fish` | completes commands and names with Tab. `axon completion --help` says how to turn it on |
| `axon run` | keeps the sessions running in this terminal until you press Ctrl+C. The background service uses this |

Axon looks at `~/.axon` every 2 seconds, so new and changed projects start by themselves. When a session stops, Axon restarts it, and Claude brings back the conversations that project had open. That works for about 4 hours, or until you archive them.

In a terminal, `axon` also says when there's a newer version. For that, it looks at Axon's releases on GitHub once a day. Set `AXON_NO_UPDATE_CHECK=1` to turn that off.

### What `axon install` changes

It's safe to run again. It:

1. adds rules to `~/.claude/settings.json`, which `axon install --verbose` lists. Claude can't edit files that decide what a session can do, or that Axon keeps for it. It has to ask you before it changes a project's `CLAUDE.md` or `.claude` folder, and before it runs commands that change your projects or stop Axon. These rules stop Claude's own tools and ordinary commands. They aren't a lock: a script that Claude runs could still change those files
2. installs the Claude Code plugin that comes with this version
3. sets up a service that runs Axon in the background, if you say yes. It uses systemd on Linux and launchd on a Mac, which come with the system
4. on Linux, asks whether to start Axon when the computer boots too, before you log in (`loginctl enable-linger`). Say yes on a computer you use over SSH, or Axon stops when you log out
5. asks whether to keep a [manager session](#the-manager) running

**Trust:** Claude Code keeps the folders you trust in `~/.claude.json`, and trusting one also covers the folders inside it. When a new project needs it, Axon asks you, and adds that one entry only if you say yes. No option says yes for you.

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
- **It can do all of this from your phone, and that includes trusting a project's folder.** Claude Code asks you to approve that, so you never have to go to the computer for it.
- It can look at projects and turn them on or off by itself. It needs your OK for everything else, such as adding, trusting or removing a project, a handoff, or restarting Axon.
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

`axon uninstall` removes the service, the plugin, Axon's rules and the program. It keeps `~/.axon`, so delete that yourself if you don't want your project setups any more. Your code folders aren't in there.

Two things stay behind. If Axon started at boot on Linux and nothing else needs that, run `loginctl disable-linger`. And Claude Code still trusts the folders you said yes to. To undo that, close Claude Code and delete the entries for `~/.axon/...` under `projects` in `~/.claude.json`.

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
