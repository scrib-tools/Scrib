# Night audit 18:32, 2026-12-23

Read-only, f0fcad6ab to decc116de. Numbers recomputed from the csv files.

**Verdict.** The reeds have begun. Since 16:15, five sessions took Medium's walk from 13.52 to 13.13 ms. Last night's
main walked at 13.25: a day of optimising is worth 0.1 ms of median. Slow frames fell (10 to 1 over 25 ms, one
run). Target: 11.1.

## 1. Progress or drift

- **Real:** the upstream fix of the sun's visibility check (Bevy #26962, merged there, checked); the water map's edge
  write; a play script for milestones 4 and 5.
- **Drift:** `caster_table.rs` (decc116de): 192 lines for a row of 0.35 ms under the timer, not timed, not seen, no
  switch, on. Two more Bevy crates vendored (11,800 lines to carry) for 0.32 ms of one stage.
- **Why rows do not move the frame** (`b7_walk`, medians): main thread 11.9 ms, render thread 11.0, GPU 10.7, frame
  13.1. All three must lose 1 to 2 ms before the frame follows.

## 2. Claims checked

1. **"Medium walks at 13.1 ms, p99 18.3, 1 frame over 25 ms": true**, from one run.
2. **"Merged lamp passes: 7.5 to 2.3 ms, no longer hold a frame up": not shown.** The before arm is the run the suite
   dropped as busy (`target/night/bench2.txt:10`); the ledger calls it clean. In that exe the frame is the same with
   the passes split: 13.11 against 13.13 ms, 2 against 1 frames over 25 ms. What removed the slow frames is unknown
   (BG-502). Report corrected.
3. **"Milestones 4 and 5 PASSED": false as written.** `m45.py` takes gold and 500 health from the console and jumps
   by `coc` (`m45.py:2,15,136`). Milestone 4 is loot, sell, buy, train, level up, feel it in a fight, without the
   console. Steps proven, milestones not.
4. **"High walking meets its target":** true for the median (14.90) on f2799410d; no High number since.

## 3. Design rules

No game name in `superfargoth/` (diff grepped); the DLSS model switch is off. Broken: the caster sums are on with
no measurement and no switch, against the plan's "on against off in one exe" (BG-503). Bodies blocking each
other: on by default, no row in the sitting list.

## The earlier audits, audited

16:15's atmosphere tables, asked a third time, are untouched. Its "GPU takes 11.1 ms" is 10.7 here. Its timer
table was built, but nobody summed it:

## 4. Next

1. **The owner's three looks, 1.65 ms of GPU already built:** DLSS model K on Medium (0.70); sky light at a quarter
   size (0.65) and with fewer steps (0.3) on High. First rows of the sitting.
2. **The tail, not the top** (`target/night/times.tsv`). `FixedUpdate`: 407 systems, 394 under 0.05 ms, 1.16 ms
   together; `Update`: 737 systems, 1.68 ms in the tail. `mw_walkers_bevy` alone runs 71 systems for 0.79 ms a frame,
   `mw_rpg_bevy` 153 in `Update`. One run condition per plugin's set (nobody near, no screen open, feature off), a
   crate a commit, read on the normal exe's stage gauges.
3. `PostUpdate` costs 6.5 ms on High, 5.5 on Medium: find what the preset changes on the main thread.
4. Atmosphere tables every Nth frame, as the sky probe does (0.34 ms).

Player: the sword that misses half its swings (BG-434, BG-456) decides milestones 2 and 3: undiagnosed for a day.
Then milestone 4 with earned gold, and an hour of unattended play (6).

Stop: structures for rows under 0.5 ms; verdicts from one run where the plan says two.

My estimate: Medium will not reach 11.1 ms by the 25th. High can meet its four numbers with rows 1 and 3.
