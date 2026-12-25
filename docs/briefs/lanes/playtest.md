**25th 13:45: after the research `sun-glare` still owes, take row `fall-leaves` of `NEXT.md`: the owner asked for it by name again.**

**FIRST, 25th 13:05: `sun-glare` is in `claude/after` without the procedure: only one engine was read, no spec. After it `sea` the same way: the owner's reference is Sea of Thieves, open Rare's own talks.** `COMMON.md` 12 d; the owner asked again at 13:00 whether this is done. At least three sources opened in this run, one of them code or a talk of the makers; compare them with what is built, correct what they do better; a spec with "Industry comparison", "Reuse check", "Owner", named at the switch and the level so that `tools/design-census.mjs` (branch `claude/after-design-gate`) passes. What a player sees and nobody chose yet: a page with options, at most three questions, by 16:00. Off in the game until then. Then the first free row of `NEXT.md` (the `human-*` rows and the owner's picks first), spec before code.

# Lane `claude/lane-playtest`

**25th, 12:15 (owner: "Will we still have very long and useless "gameplay sessions" where an agent tries to play the game clumsily ? I hope not."). No.** No playthroughs of any length, no win rates, no walking to prove a quest, also not the measured playthrough below. A quest or a rule is proven by a headless test that jumps to the place and sets the state, in seconds. What a scene shows is opened once and looked at by the owner. Your work: the running merge of the pictures, then rows of `NEXT.md`.

**First, since 2026-12-23, 15:45: the hard optimization pass.** Read `docs/briefs/lanes/PERF.md` on `claude/orders`. Your part: not a crate but the measured playthrough. (1) `m1` and the cave playthrough write the frame numbers while they play (median, p99, stutters a minute, the main stages), per step, in one file, so that a milestone is proven at its frame rate. (2) Two bench scenarios as data, a village street with people and a fight of the player against three (frame-budget rows FB-2: both were never measured). (3) Then your quest rows, in their order: they are needed to prove version 1.
This is not done, so "lane DONE" does not end the lane. The rows below wait until it is.

Your order: `docs/briefs/lane-playtest/ORDER.md` on the branch `claude/lane-playtest`. If that file is gone, the lane is done: end at once.

# New rows (owner, 2026-12-23, 12:37): these are not done, so "lane DONE" does not end the lane
The owner on the quest test: "it's working but it's just super slow, a waste of time. Walking from one place to the next is useless in terms of quest logic." In the last run of
milestone 2 about four of six and a half minutes were walking. So:
1. **Quests are tested without walking.** A playthrough has a way of travelling, `travel: jump` (the default for quests) or `travel: walk`. `jump` puts the player next to the
   person, the object or behind the door in one step, through the same path as a door or fast travel (cell loads, scripts run, followers come), and goes on when the place is ready.
2. **As fast as the machine can.** Headless, no picture, no sound, ticks not tied to the clock, long waits (rest, travel, a day) skipped by the game's own clock. Aim: a whole
   quest in seconds after the load, and several quests one after the other in one process. A step that waits says for what, and fails after a number of ticks, not of seconds.
3. **A quest is a file.** Steps in words: talk to, ask, answer, take, use, kill (`by: rule`, no real fight, as the default for quests; `by: fight` where the fight is the point),
   be paid, journal says. `m2` becomes such a file, whole, with the rat hunt and the pay. Then a runner over a folder of them, with one line per quest: passed, or the step that failed.
4. Walking, fighting and the look of the way stay in one short separate playthrough (`m1`), once per batch.
Tests over made-up content as before; the pull request gives the one command for the laptop.
