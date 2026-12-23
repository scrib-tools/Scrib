# Lane `claude/lane-playtest`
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
