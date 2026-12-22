# Axon

Axon keeps a Claude Code session running for each of your projects. It starts `claude remote-control` in every project and restarts any session that stops, so you can always reach every project from the Claude Code web interface.

Axon is a single Rust program and needs no other apps.

> **Status:** early, but working. Axon reads projects, keeps their sessions running, and can run in the background.

## Install

You need Linux, [Rust](https://rustup.rs) 1.89 or newer, and Claude Code. You don't need to clone this repo.

```
cargo install --locked --git https://github.com/joeboylson/axon
axon install
```

`axon install` is safe to run again. It:

1. creates `~/.axon`
2. adds rules to `~/.claude/settings.json`. Claude can't edit any `axon.code-workspace` or `axon.settings.json`, because those decide what a session can do. It also can't edit the manager's folder or a project's records. Claude has to ask before running `axon new`, `axon add-folder`, `axon remove`, `axon handoff`, `axon nightly`, `axon manager` or `axon journal every`
3. installs the Claude Code plugin from GitHub, or updates it
4. asks whether to run Axon in the background. If yes, it sets up a systemd user service (part of Linux) that keeps Axon running after the terminal closes and starts it each time you log in
5. if yes, asks whether to also start Axon when the computer boots, before you log in (`loginctl enable-linger`)
6. asks whether to keep a [manager session](#the-manager) running

If Axon already runs in the background, it skips the questions and restarts it instead.

While it runs in the background:

| Command | What it does |
| --- | --- |
| `journalctl --user -u axon -f` | shows what Axon is doing |
| `systemctl --user restart axon` | restarts it and every session |
| `systemctl --user stop axon` | stops it and every session |

## Update

```
axon update
```

This gets the newest version from GitHub, then runs the new version's `axon install`. If Axon runs in the background, that briefly disconnects your sessions while it restarts. If there's nothing new, it changes nothing. If an update gets interrupted, run `axon install` to finish it.

## Running it

| Command | What it does |
| --- | --- |
| `axon` | keeps a Claude session running for every project in `~/.axon` |
| `axon list` | shows each project, its code folders, and whether its session is `running`, `off`, `not running` or `handing off`. `running` means its program is open, not that it's connected |
| `axon new <name> <folder>...` | creates a project in `~/.axon` for one or more code folders |
| `axon add-folder <name> <folder>...` | gives a project more code folders |
| `axon off <name>` | stops a project's session and keeps it off, even after a reboot. Offers a [handoff](#handoffs) first. Without one, its open conversations come back only if you turn it on again within about 4 hours |
| `axon on <name>` | turns a project back on |
| `axon remove <name>` | shows what's in a project's `~/.axon` folder, then deletes it if you answer `y`. Your code folders are not touched |
| `axon journal [name]` | shows what Claude noted down, for one project or all of them |
| `axon journal ask [name]` | asks running sessions to add a line now, for one project or all of them |
| `axon journal every <name> <minutes>` | sets how often Claude has to add a line in a project, or `0` for never |
| `axon handoff <name>` | swaps a project's conversation for a fresh one that knows where it stopped |
| `axon nightly on [HH:MM]` or `off` | does that every night for projects with new work |
| `axon manager on` or `off` | keeps a session running for managing Axon by chatting with Claude |
| `axon install` | sets up everything Axon needs, safe to run again |
| `axon update` | gets the newest version from GitHub |

If you run `axon` in a terminal, stop it with Ctrl+C. Using `kill` on Axon alone leaves its sessions running.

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
- **Axon writes `.claude/settings.json`** in this folder before each start. It sets `permissions.additionalDirectories` to the code folders so Claude can work in them, and leaves every other setting alone.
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
- Every folder outside `~/.axon` is a code folder. You can list as many as you like.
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
| `journalEveryMinutes` | `30` | how often Claude has to add a journal line while it works. `0` means it's never made to. `axon journal every` changes this for you |

If Axon can't read the file, or finds a setting it doesn't know, it says so and leaves a running session alone. It doesn't start a new one until the file is fixed.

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

1. Claude checks the real state and saves a note in `~/.axon/<name>/records/handoffs/`. Every open session in the project has to. If one doesn't manage it within 5 minutes, for example because it's busy with a long job, nothing is closed.
2. Axon closes the conversation and starts a new one. The project can't be reached for about 3 minutes, because Claude's server holds on to the old connection for that long.
3. The new session reads the note, checks what changed since, and posts "Where we were".
4. After that, it asks to archive the old conversation. Claude Code always asks you for that, so it takes one tap. Until then the old one stays in your list, offline.

Anything a session runs in the background stops when it closes.

**Every night:** `axon nightly on 03:00` does this for every project that has new journal lines since its last handoff. If the computer is asleep at that time, it still happens up to an hour later. `axon nightly off` stops it, and it's off unless you turn it on.

## The manager

The manager is an optional session for managing Axon by chatting, for example from your phone: "what's running?", "turn off site", "add a project for this folder". Turn it on with `axon manager on`. It shows up as `[axon:<your computer>] manager`.

- It runs in `~/.axon/manager/`, has no code folders, and is told to leave project work to the project's own session. That's an instruction, not a lock.
- It can list projects and turn them on or off by itself. It needs your OK to add or remove a project, or to add a folder.
- Its instructions are in `~/.axon/manager/CLAUDE.md`. Axon replaces that file on every update, and gives the manager the current version each time its session starts.
- `manager` can't be used as a project name.

Its setting is in `~/.axon/axon.settings.json`, which holds settings that aren't about one project:

| Setting | Default | What it does |
| --- | --- | --- |
| `managerSessionEnabled` | `false` | whether Axon keeps the manager session running. `axon manager on` and `axon manager off` change this for you |
| `nightlyRestartEnabled` | `false` | whether projects with new work get a [handoff](#handoffs) every night. When it's off, Axon never restarts a session on a schedule |
| `nightlyRestartTime` | `"03:00"` | when, in your local time |

## Claude Code plugin

This repo is also a Claude Code plugin, and `axon install` installs it. It has the hooks (small programs Claude Code runs at set moments) that keep the [journal](#the-journal) going, and a skill that creates new projects by running `axon new`. Start it with `/axon:new-project`, or ask for a "new axon project".

## Uninstall

1. If Axon runs in the background, turn that off first:

   ```
   systemctl --user disable --now axon
   rm ~/.config/systemd/user/axon.service
   ```

2. Remove the plugin and the program:

   ```
   claude plugin marketplace remove axon
   cargo uninstall axon
   ```

3. In `~/.claude/settings.json`, delete the rules that mention `axon` from `permissions`.
4. If you chose to start Axon at boot and nothing else needs it, run `loginctl disable-linger`.
5. Delete `~/.axon` if you don't want your project setups any more. Your code folders aren't in there.

## Working on Axon

From a clone of this repo:

1. Before the first `axon install`, tell Claude Code to use the plugin from this folder:

   ```
   claude plugin marketplace add "$PWD"
   ```

2. Install and run your local version:

   ```
   cargo install --path . && axon install
   ```

`axon update` replaces your local version with the one on GitHub.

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
src/
  main.rs            reads the command and runs it
  paths.rs           every file and folder outside the repo that Axon touches
  project.rs         reads the projects in ~/.axon
  supervisor.rs      `axon`: keeps the sessions matched to ~/.axon and restarts any that stop
  new.rs             `axon new`
  add_folder.rs      `axon add-folder`
  switch.rs          `axon off` and `axon on`
  remove.rs          `axon remove`
  manager.rs         `axon manager`
  journal.rs         `axon journal`
  handoff.rs         `axon handoff`
  process.rs         finds running sessions
  records.rs         where a project's log, journal and handoffs are
  nightly.rs         `axon nightly`
  hook.rs            what Claude Code runs to keep the journal going and wake sessions
  install.rs         `axon install`
  update.rs          `axon update`
  command.rs         runs other programs, like `cargo` and `systemctl`
  service.rs         runs Axon in the background with systemd
  prompt.rs          yes/no questions
  settings.rs        the Claude settings Axon manages
  trust.rs           marks a new project trusted in ~/.claude.json
  test_dir.rs        a temporary folder for each test
  json_file.rs       careful edits to JSON files Claude Code also uses
```
