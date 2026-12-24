# Night audit 16:15, 2026-12-23

Read-only, b92e0b576 to 23bb296ba, six code commits. Numbers recomputed from the csv files.

**Verdict.** The best aimed two hours of the relay: measure, cause, repair, measure. No drift, no over-optimising yet.
But the frame rate is where it was last night: batch 6 cost Medium 1.1 ms and the day won it back. The plan aims its
next two steps at guesses.

## 1. Progress or drift

- **Medium's Balmora walk:** 13.25 ms (before batch 6), 14.31 (batch 6), 13.9 (repaired), about 13.4 expected with
  today's new default (not measured). Target 11.1. Net against last night: nothing.
- **Slow frames got worse and stayed so:** over 25 ms 6 before batch 6, then 14, 15, 14 and 9 (BG-499).
- **For a player:** milestone 3 passed once (`target/night/m3-b6.txt`). Milestone 4 stops at a walk that finds no way
  (BG-500); 5 and 6 were never played. V1 is all six, in two days.

## 2. Claims checked

1. **"Medium walks at 13.9 ms": true** (13.96, 13.89; p99 22.1, 19.8), of the build *before* the default that ships.
2. **"One thread saves 0.5 ms in each of two groups, so it is on": true in the stages** (fixed loop 3.14, 3.11 to 2.63,
   2.58; `update` 2.98, 3.03 to 2.57, 2.56), wired in the game (`mw_exterior_bevy/src/exterior.rs:494`,
   `sf_app_bevy/src/executors.rs:36,44`). **Not done:** no build with it on has run, been played or measured (BG-498).
3. **"One cause of the stutter is gone" (BG-497): true for the tick** (87 ticks over 2 ms, now 0 of 4,650 frames;
   `sf_world/src/products.rs`). A player sees no difference: the slow frames did not fall. Report corrected.
4. **Wrong in the plan:** O5's `drive_streaming` at 1.28 ms is from 27 traced frames before BG-497's fix; the game's
   gauge says 0.22 (`stream/drive/ms`, `o1_walk`). O7's 1.84 ms of transparent surfaces is 0.19 on the walk.

## 3. Design rules

None broken: no game name in `superfargoth/` (diff grepped), no content in Rust, the look-changing lamp limit is off,
BG-497 is the design, not a patch. Still on without the owner's look: bodies blocking, edge slide.

## The earlier audits, audited

14:00 was right and followed within 90 minutes. The drift audit of 12-21 listed the atmosphere tables redrawn every
frame as free fruit: still 0.34 ms today, untouched.

## 4. Next

Frame time, cheapest first:

1. **Run what ships:** one sitting, Medium and High, walk and standing, the pair against both off; one `m3.py` on it.
2. **One timer run, three tables.** Over their lines: fixed loop 2.6 against 1.0, `update` 2.57 against 1.5,
   `post_update` 5.4 against 3.5. The first two are 2.7 ms over, in our own crates, and now sum to their wall time.
3. **Medium's GPU takes 11.1 ms alone, the whole target.** Passes that cost the same on both presets: water level
   map and velocity 0.69, sky light 0.63, atmosphere tables 0.34, fog inject 0.31: must each run every frame?
   DLSS's own pass is the largest line: 2.71 on Medium, 2.09 on High.
4. Lamp limit 4, today's only measured cut of slow frames (1 and 6 against 14 and 9): the owner's look.

Features: play milestones 4, 5 and 6 while builds run.

Stop: vendoring Bevy crates for guessed gains (only for a table row of 0.5 ms or more); traced numbers as
targets; a new switch per stutter cause without a bench; sessions of 8 minutes at 3 dollars each.

My estimate: Medium will not reach 11.1 ms by the 25th (2.8 ms of main thread, 1 ms of GPU missing). High's
median holds; its p99 is reachable.
