# Rules for every cloud lane of Scrib

Read this first. It wins over the lane's order, its prompt and CONTRIBUTING.md where they differ. It changes: read it again at the start of every slice
(`git fetch origin`, `git show origin/claude/orders:docs/briefs/lanes/COMMON.md`). Only the coordination writes on `claude/orders`.

1. **End date: 2026-12-25 14:00 Asia/Bangkok.** It replaces every other date. If it has passed, end at once. **Version 1 is ready on the evening of the 25th** (owner, 2026-12-23):
   - Until 2026-12-24 20:00: your rows. After 2026-12-24 12:00 start nothing that cannot be READY by 20:00.
   - From 2026-12-24 20:00: no new row. Merge `origin/main`, clear conflicts, repair what the review and CI name, say exactly how to try it, name the READY hash.
     What is not finished stays behind its switch, off, or stays on the branch with its state written down for whoever goes on later.
2. **The goal** (owner, 2026-12-23): version 1 of a state-of-the-art game engine in Bevy, with Morrowind as its showcase. Engine first: a mechanism any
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
4. **Magic: only through the new spec** `superfargoth/docs/specs/magic.md`, which `claude/lane-items` writes and owns. The owner answered the magic sheet on
   2026-12-23 (the answers are in `items.md`), so magic needs no second sheet. No other lane adds spells, effects or ways to cast before that spec is on its
   branch, and then only what the spec gives that lane. Still no straight ports of Morrowind's enchanting, soul gems, recharging or spellmaking: they come
   back as data on the new layer. What is built stays, switched off. Faults named by a review or a red CI are still repaired.
5. When your pull request's first line says `lane DONE`, end at once, unless your file in this folder has a row that is not done.
6. **One CI run per finished slice** (2026-12-23, 12:15). All lanes share about five runs at a time, a run takes 35 to 50 minutes, and most were cancelled by the
   next push before they ended, so finished work waited behind them.
   - Still push after every commit that compiles, but put `[skip ci]` at the end of the message of the last commit in the push. No run starts, and one that is running goes on.
   - When a slice is finished and you mean to write READY: push its last commit without the mark (or an empty commit). That is the hash for READY. While its run is
     queued or running, push only with the mark.
   - Instead of the runs in between, run clippy and the named tests of what you touched in your own session, as before. A red run is repaired in one push without the mark.
   - READY only ever names a hash whose own run is green, never one with the mark.
7. **Optimization comes before new features** (owner, 2026-12-23, 15:45): `docs/briefs/lanes/PERF.md`. Lanes `touch`, `menu`, `climb` and `people` go on with their own rows, and nothing they add may run when it has nothing to do.
8. **After version 1** (owner, 2026-12-24): a lane whose file begins with "AFTER V1" follows `docs/briefs/lanes/AFTER-V1.md`, which for those rows wins over points 1, 5, 6 and 7. Its dates and its branch replace the ones here and in the prompt.
