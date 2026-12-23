# Rules for every cloud lane of Scrib

Read this first. It wins over the lane's order, its prompt and CONTRIBUTING.md where they differ. It changes: read it again at the start of every slice
(`git fetch origin`, `git show origin/claude/orders:docs/briefs/lanes/COMMON.md`). Only the coordination writes on `claude/orders`.

1. **End date: 2026-12-27 09:00 Asia/Bangkok.** It replaces every other date. If it has passed, end at once.
2. **The goal** (owner, 2026-12-23): a state-of-the-art game engine in Bevy within a few days, with Morrowind as its showcase. Engine first: a mechanism any
   game can use, proven on made-up content; Morrowind is data and an adapter on top. A port of one game's rules into `bevyrrowind/` with nothing general under it is not a finished row.
3. **A sheet before each big feature** (owner, 2026-12-23). Big = a new system, or something that decides how the game feels or what a player can do. Not big: a
   bug, a row under a spec the owner has seen, wiring, tests, tools for developers.
   - One page for the owner, a self-contained HTML file on your branch: `docs/reviews/sheet-<feature>-<date>.html`. In it: what the player gets, in player
     terms; how three to five of the best games do it; two or three options, each with what it feels like, its cost and its risk; your recommendation; at most
     four questions. No crate names, no internal IDs, no paths. A small drawing or clickable sketch where it helps.
   - Every claim about a game comes from a source you opened in this run, linked in the sheet. Never from memory, never from the summary a search shows. A
     host that is blocked: find another source, or leave the claim out.
   - Put the line `SHEET FOR THE OWNER: <path> at <hash>` into the pull request's description, directly under its first line. The answer comes as a comment of the coordination.
   - Until the answer: build only what every option needs, or take your next row. Never wait idle, never build one option as if it were chosen.
   - This replaces "the owner delegated them" for big features. Smaller design questions stay yours: decide from opened sources, write "(decided by the agents, owner to confirm)".
4. **No more Morrowind magic** until the owner has gone through the magic brainstorm: no new row of enchanting, soul gems, recharging, spellmaking or new spell
   effects, in any lane. What is built stays, switched off. Faults named by a review or a red CI are still repaired.
5. When your pull request's first line says `lane DONE`, end at once, unless your file in this folder has a row that is not done.
