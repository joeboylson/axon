# CLI rules

How a command-line tool should behave. Every new one follows these, and so does every change to an old one. They come from what Stripe, Supabase, the GitHub CLI, Vercel, Fly.io, Tailscale, Docker, uv, Cargo and [clig.dev](https://clig.dev) do well. Axon is the worked example: its output is shown below.

The one idea behind all of them: **say what happened, what's wrong, and what to do next. In as few lines as possible.**

## 1. The tool by itself

- **Typing only its name is safe.** It shows how things are, and changes nothing. It never takes over the terminal.
- **Long-running work has its own command,** such as `axon run`, and a background service uses that.
- **It works without reading anything first.** One line installs it, it goes straight into setup, and setup ends with the next command to type.

## 2. Commands

- **Use short, everyday words:** `new`, `list`, `open`, `on`, `off`, `start`, `stop`, `restart`, `logs`, `remove`, `update`, `doctor`, `uninstall`.
- **One way to say each thing.** Suggest words from other tools (`rm` → `Did you mean remove?`) instead of accepting them. Harmless ones, like `ls`, may just work.
- **Guess what's obvious, and show the guess.** `axon new` uses the folder you're in and suggests its name. Don't guess when it could be wrong, or for anything that deletes.
- **Hide the system's own commands.** The user types `axon restart`, never `systemctl` or `launchctl`.
- **Act on one thing when that's enough.** Never restart everything because one item changed.

## 3. Errors

- **At most 3 lines.** Never answer a mistake with the whole help.
- **Say what's wrong, then how to fix it,** with the exact command:

  ```
  $ axon off
  axon: which project? You have: shop, site
    axon off <project> [--handoff | --no-handoff]

  $ axon off stie
  axon: there's no project called "stie". Did you mean "site"?
  ```

- **Suggest, never run, the guess.** Only suggest when it's close: 2 letters off at most, and no more than half the word.
- **Say what didn't happen** when something stops halfway: "so nothing was removed".
- **Errors go to stderr and end with a code that isn't 0.** Normal output goes to stdout.
- **Never show a crash, a stack trace or an internal name** for something the user can cause.

## 4. Status

- **Say why something isn't working, and the command that fixes it, on the same line.** "Not running" alone isn't an answer.

  ```
  Axon is running in the background

  api   off          run: axon on api
  shop  needs trust  run: axon trust shop
  site  running      ~/code/site
  ```

- **Start with the thing everything depends on.** If the service is down, say that once, at the top.
- **Show stopped items too.** They're usually why the user is looking.
- **Only claim what's true.** If "running" doesn't mean "connected", don't say connected.
- **Plain aligned columns.** No boxes, and no numbers nobody asked for. Write the home folder as `~`.

## 5. Finishing

- **End with the result, and where to go:** a link, a name to look for, or the next command.

  ```
  ✔ site is running
    Open it:       https://claude.ai/code/session_…
    On your phone: "[axon:laptop] site"
  ```

- **`✔` only when it really happened.** If the thing exists but can't work yet, say so instead.
- **One line per step.** Details go behind `--verbose`, or in the README.
- **For something that takes minutes,** print a line as each step finishes, and say that Ctrl+C only stops the watching.
- **Nothing to do is fine:** "✔ Axon is already running", and exit 0.

## 6. Questions

- **Ask in plain words, about what it means for the user.** Not which setting changes in which file.
- **Enter takes the safe answer,** and the capital letter shows it: `[Y/n]` or `[y/N]`. Safe means nothing is lost: "Save a note first? [Y/n]", "Remove it for good? [y/N]".
- **Silence is never an answer.** Without a terminal, stop with an error that names the option to use:

  ```
  axon: nobody can answer that here, so nothing was removed. If you're sure: axon remove shop --yes
  ```

- **Every question has an option or argument that answers it,** so scripts and AI agents never get stuck.
- **Except consent.** Trust, access and permissions need a person. There's no `--yes` for those, and the message says who has to answer.
- **Before deleting, show what goes and what stays.** A y/n is enough if the user can recreate it.

## 7. Help

- **`--help` and `-h` work after every command,** and never do anything else. `help <command>` works too.
- **The main help fits one screen:** one sentence on what the tool is, 3 examples, then the commands in groups, with one line each.
- **A command's help is short:** what it does, how to type it, and an example if the arguments aren't obvious.
- **`--version` prints the name and version.**

## 8. Scripts and AI agents

- **The same words with and without a terminal.** Without one, leave out questions, waiting, opening a browser and news about updates.
- **Exit code 0 means it did what was asked.** An agent believes that.
- **Stop quietly when the reader has enough,** as in `axon list | head -1`.
- **If color is added,** only use it in a terminal, turn it off for `NO_COLOR`, and never let it be the only sign of something.

## 9. Installing, updating and leaving

- **One line installs it, without other tools.** Check the download before it replaces anything.
- **Ask before changing a shell profile,** change one file, and show the line.
- **Check what it depends on first,** before changing anything: is it there, and signed in?
- **Never update by itself.** Say there's a new version, at most one lookup a day, only to a person, and with a way to turn it off.
- **An update says which version it went from and to,** with a link to what's new.
- **`doctor` finds every problem,** prints only problems, each with its fix, and changes nothing.
- **`uninstall` takes out all it put in,** keeps the user's own data, and says what's left.

## 10. Words

- **Write for someone who has never seen the tool.** No jargon, no filler, active voice.
- **"To start it: axon start".** Every hint looks like this: what for, then the exact command.
- **No blame and no jokes.**

## Check before you ship

1. Type only the tool's name, a misspelled command, and each command without its arguments. Is every answer short, right and useful?
2. Run each command that asks something with `< /dev/null`. Does it stop with an error instead of guessing?
3. Break each thing it depends on. Do the list and `doctor` say why, and does the suggested command fix it?
4. Install it on a clean computer with only the README's first line. Do you get to a working result without looking anything up?
