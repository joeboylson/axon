# {name}

This folder holds Axon's files for the **{name}** project. It is not where the work happens.

- **Do the work in the code folders.** They are every folder listed in `axon.code-workspace` except this one. Axon gives this session permission to work in them.
- **Read each code folder's own `CLAUDE.md`** before working there. Claude doesn't load those automatically from here.
- **To add a code folder, run `axon add-folder {name} <folder>`.** Only do it when the user asks. You can't edit `axon.code-workspace` directly.
- **Don't edit `.claude/settings.json`** unless asked. Axon rewrites the folder list in `.claude/settings.json` from the workspace file every time it starts the session.
