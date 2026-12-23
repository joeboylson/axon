---
name: new-project
description: Create a new Axon project in ~/.axon. Use when the user says "new axon project", "add a project to axon", or "make an axon workspace".
---

1. If not given, ask for the project name and the full path to each code folder. There can be more than one.
2. Ask the user whether Axon may mark the new folder trusted in `~/.claude.json`, so the session can start without a trust prompt.
3. Run `axon new <name> <folder> [<folder>...]`. If the user said yes, pipe in the answer: `echo y | axon new ...`. It creates `~/.axon/<name>/` with its `axon.code-workspace` and `CLAUDE.md`, and stops with an error if the name is taken or a folder doesn't exist. Without an answer, the project is created but can't start until the user says yes to `axon trust <name>`. Don't write those files by hand.
4. Pass on what `axon new` printed.
5. Ask whether to open it in VS Code. If yes: `code ~/.axon/<name>/axon.code-workspace`.
