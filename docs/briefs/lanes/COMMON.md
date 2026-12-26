# Rules for every cloud lane of Scrib

**25th 20:12: THE LAST CUT IS MADE (b2e869317, `ci/after23`).** What comes now is not in tonight's `main`. Merge nothing more into `claude/after` except a repair of a test this run names as red. Bring your slice to a compiling, committed state on your own branch, write the handoff in `docs/briefs/after/<feature>.md` (what it is, on or off, how to try it, what is missing, the next step), push, end by 22:00. Start no new row.

**25th 19:03: STOP houses for made-up worlds (`sheet-world-houses`), the owner: "don't spend any tokens in this". Commit nothing more on it, take your next row.**

**25th 18:35: NEW ANSWERS OF THE OWNER, `docs/briefs/lanes/OWNER-1800.md`** (`claude/orders`): night visitors, wild animals, spell words, ships, rapids, wading, under water, cloudy day, sun glare, the starter quest and its people, faces and eyes, stumble (Delirium), knockdown, brushing, foot steps, call-outs, cover, bridges, mods, typing with a controller, gold frame. Read it now and at every slice; if your feature is in it, that is your next work, into `claude/after` by 20:10 (the last candidate for `main` is cut at 20:15; only whole, tested code, the rest stays on your branch with a handoff).

**25th 16:00: THE OWNER HAS ANSWERED THE OPTION PAGES (15:19).** Read `docs/briefs/lanes/OWNER-1519.md` now, find your feature, build what they chose; their words win over the page and over your spec, and the spec's part "Owner" gets them. In short: moss B (`ground`; outside, not in lived-in houses), footprints B, mud and sand too (`ground`), deep snow B, tunable per boots and people (`ground`), rain on the screen A, only outside, fades in aim and fight (`ground`), clothes and armour B (`dress`), skin ways 1 and 2 as the player's choice, 1 by default (`looks`), mounts B, whistle with its own key and pad button (`ride`), playing together A, A, A (`net`), step sounds C, own sneaking silent, falling leaves B, seasons count, but off for Morrowind by default, human faces B, like a real person when in doubt (`climb`), world reacts A first, fire burns friends too, burning grass early (`items`), storm sea: all recommendations. Not answered: eyes.

**25th 16:10: before EVERY merge into `claude/after`, run `node tools/design-census.mjs --check` and `node tools/tunables-catalog.mjs --check`** (seconds, no build). Red: repair it first (the spec line, the three opened sources, the catalog row). Today five switches, a crate and five levels came in without, and the step into `main` stood still. **Everything for tonight is in `claude/after` by 19:00; after that only repairs.**

**NEWEST ORDER, 25th 09:55 (owner: as many features as possible today, the subscription ends tonight). It wins over every line below, also over older dates in this file:** first the faults `UI-PASS.md` names for your part, then at once your feature branch and its way into the common branch `claude/after`: the top of `AFTER-V1.md`. You may push to `claude/after` and to `claude/ui`, whatever your task's first message says about other branches; never to `main`, never with force. **Owner, 11:35: everything is merged tonight, nothing stays on a side branch: into `claude/after` by 19:00 (top of `AFTER-V1.md`).** New rows until 17:00, all merged and pushed with a handoff by 21:30, end at 22:00.

**FIRST, since 2026-12-25, 02:55: `docs/briefs/lanes/UI-PASS.md` on `claude/orders`.** The owner's order: every screen of the interface, one lane each, for version 1. It comes before your row and wins over every other file. Commit your running slice, then change over.

Read this first. It wins over the lane's order, its prompt and CONTRIBUTING.md where they differ. It changes: read it again at the start of every slice
(`git fetch origin`, `git show origin/claude/orders:docs/briefs/lanes/COMMON.md`). Only the coordination writes on `claude/orders`.

1. **End date: 2026-12-25 22:00 Asia/Bangkok.** It replaces every other date. **One exception (25th 23:25): lane `water` goes on until 2026-12-26 12:00 with the storm sea, `STORM.md`, and nothing else.** Every other lane: If it has passed, end at once. **Version 1 is ready on the evening of the 25th** (owner, 2026-12-23):
   - Until 2026-12-24 20:00: your rows. After 2026-12-24 12:00 start nothing that cannot be READY by 20:00.
   - From 2026-12-24 20:00: no new row for version 1 (new work comes from `NEXT.md`, point 5). Merge `origin/main`, clear conflicts, repair what the review and CI name, say exactly how to try it, name the READY hash.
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
5. **A lane is never without work** (owner, 2026-12-24, 17:39: "make sure we are always filling all the lanes"). When your own rows are READY, wait for CI or a review, or your pull request says
   `lane DONE`, do not end and do not wait. First the row your lane already has: a branch `claude/after-*` whose own first commit is `Claim: <your lane>` and whose handoff is not finished; go on there. Has it none, take the first free row of `docs/briefs/lanes/NEXT.md` on this branch, as it says there. Between two slices look at your pull request: repairs for
   version 1 come first. End only when your room runs out: then push, write the state down, so that the next run goes on at once.
   **Say that you are at work** (2026-12-24, 18:58; two runs of one lane built the same slice): the 60-minute check comes first; if you go on, your first act on the branch, before you read or build anything more, is an
   empty commit `At work: <your lane> [skip ci]`, pushed. Refused, or a commit `At work:` younger than 60 minutes that is not yours: another run has the branch, end at once.
   **Say that you stop** (2026-12-24, 22:55; lanes stood empty for an hour after a slice): one finished slice is no reason to end, take the next one. When you do end, your very last commit on the branch you worked on is an empty
   `Free: <your lane> [skip ci]`, pushed after the handoff, never while an agent or a build of yours still works. A newest commit `Free:` cancels every 60-minute rule, here and in the lanes' files: the next run starts on that branch at once.
   Every lane is started once an hour; a run that finds another at work ends within a minute, and that is right.
6. **One CI run per finished slice** (2026-12-23, 12:15). All lanes share about five runs at a time, a run takes 35 to 50 minutes, and most were cancelled by the
   next push before they ended, so finished work waited behind them.
   - Still push after every commit that compiles, but put `[skip ci]` at the end of the message of the last commit in the push. No run starts, and one that is running goes on.
   - When a slice is finished and you mean to write READY: push its last commit without the mark (or an empty commit). That is the hash for READY. While its run is
     queued or running, push only with the mark.
   - Instead of the runs in between, run clippy and the named tests of what you touched in your own session, as before. A red run is repaired in one push without the mark.
   - READY only ever names a hash whose own run is green, never one with the mark.
7. **Optimization comes before new features** (owner, 2026-12-23, 15:45): `docs/briefs/lanes/PERF.md`. Lanes `touch`, `menu`, `climb` and `people` go on with their own rows, and nothing they add may run when it has nothing to do.
8. **After version 1** (owner, 2026-12-24): a lane whose file begins with "AFTER V1" follows `docs/briefs/lanes/AFTER-V1.md`, which for those rows wins over points 1, 5, 6 and 7. Its dates and its branch replace the ones here and in the prompt.
9. **The direction** (owner, 2026-12-24): a general reviewer looks every four hours whether we still build the right engine. At the start of every slice read
   `git show origin/claude/direction:docs/reviews/direction.md` (if it exists). A line with your lane's name there (STOP, CHANGE, SPLIT) comes before your next row. It never adds a feature and never
   overrules the owner. You think it is wrong: say why in your pull request or handoff, with the code, and go on with the row.
10. **No nitpicks.** A slice gives a player, a modder or the next game something, or repairs what they would notice. More than two rounds on one detail: write it down and take the next row.
11. **Words on the screen** (owner, 2026-12-25: "for all the UI elements that you write yourself, always use a UI skill or a writing skill"). Every label, hint, question, error and empty state you write: first the genre's own word, in `bevyrrowind/` Morrowind's ("Disposition", not "likes you"). Else: a button says what it does ("Delete save", not "Confirm"); a question names what will be lost; an error says what happened and what to do next; no jokes, no developer's words (toggle, preset name, enabled), no "please", no dash chains or slogans; under 60 letters for a label, one sentence for a help line; the same thing has the same name everywhere. If a UI writing skill is there, use it. Read all your new texts once more in a row before you push.
12. **Research, brainstorm, spec, then code. Every feature, every time** (owner, 2026-12-25: "it's very important we follow this procedure every time and that it's enforced"). The haste of the last days had cut it short ("no sheet and no waiting"); that is over.
   a. *Research:* how shipped games and engines do it, at least three sources opened in this run and linked, one of them code or a talk of the makers; what exists in Bevy, in crates, in open projects; what our ledger and wiki already know.
   b. *Brainstorm:* whatever a player sees, hears or does gets a page with two to four options before it is built (`docs/reviews/sheet-<feature>-<date>.html`, sketches or clickable, one recommendation, at most three questions in plain words). No page is needed when the owner's own words already fix the design: quote them with the date. While the page waits for its answer: research the next row, or build only what every option needs.
   c. *Spec:* `docs/specs/<feature>.md` of the part, with the sections "Industry comparison", "Reuse check" and "Owner" (the page and the answer, or the quote). Then the code. The first commit of a feature branch is its spec, not its code.
   d. *A feature that is already half built* without a to c: at your next slice you do the missing step first, compare what is built with what you found, and correct it; the handoff says what changed.
   Not for repairs, moves of code, tests and tools.
