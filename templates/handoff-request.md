The user asked Axon for a handoff. This session gets closed after you save a handoff note, and a new one takes over with only that note. If you're in the middle of something that mustn't be cut off, don't save a note: finish that instead, and nothing gets closed. Write it now, save it, then stop. Don't start anything new.

First check the real state. Don't write from memory. In each code folder run `git status` and look at the branch and any open pull request. List background jobs, watchers and scheduled checks this session started: they stop when it closes.

How to write it: short and direct, plain words, real names of files and branches, at most 100 lines. Point to files instead of copying them. Start with one heading that names the work, then:

1. **Goal right now:** what the user is trying to get to, in their words where possible.
2. **Running now:** anything still going, how to check it, and what should happen when it finishes.
3. **Done:** what changed, and the results that matter.
4. **The user's decisions:** what they chose or ruled out and why, and how they like to work.
5. **Waiting on the user:** open questions, and anything only they can do.
6. **Next steps:** in order, and what each is for.
7. **Gotchas:** traps found the hard way that aren't written down elsewhere.
8. **Key files:** the few to read first.

Leave out a part that has nothing in it. If no work was done, say so in a line or two.

Save it with one command:

axon handoff-save <<'AXON_NOTE'
# <what this is about>
...
AXON_NOTE
