# Night audit 14:00, 2026-12-23

Read-only, on 62cc6168b to 4a6a40691 (`night/batch6`, 255 commits ahead of `main`).

**Verdict.** Many features, real ones. For the frame rate: one bench in twelve hours, of a version that no longer exists, and
100,000 new lines behind it without a number. The engine is not ready to be optimised where it is slowest: the
walk's main thread takes 13.6 ms and the measurements name 2.5 of them.

## 1. Progress or drift

- **Real, for a player:** batch 4 on `main`, CI green (run 51244544046). Found by playing and fixed: no lock-on on people
  (b74d07be1), swings from a longsword's distance (536f205b0, 8e69a3818), bows without clips and every test level crashing
  (c7a5b3188), a potion lost by a save (d1fcba921).
- **Frame rate: nothing since 02:38.** The newest optimised exe is of 02:33. Batches 3 to 6 have no frame number.
- **Drift:** 03:20 to 05:10 went to making a script win the cave; still lost, cause unknown (BG-456). The plan stopped it.
- **V1 does not match the plan to reach it.** V1 is six milestones in one go. Played: 1 and 2. Milestone 3 is lost four
  times of five; 4, 5 and 6 were never played. Batch 7 adds features instead.

## 2. Claims checked

1. **"Weapons deal their own damage by default": true on the batches, false on `main`** (`mw_combat/src/modern.rs:98`).
   Corrected.
2. **The frame table: true numbers of an old version** (`perf.md:8`). Its csv (`target/perf/c27e_walk`) says more: on
   Medium the main thread's stages sum to 11.9 ms, over the 11.1 target alone. `update` is 2.93 ms (1.4 on 30 November,
   `frame-budget.md:111`), the fixed loop 2.48 (1.67), `post_update` 6.69 (budget 3.5). Added.
3. **"Built, switched off": true**, all eight default to `false`. But on by default and never seen working in the game:
   body blocking (3b79441a7, no switch), `interact.motion.enabled`, `mw.ladder_climb.enabled`, `mw.use_gesture.enabled`.
4. **"Blocked: nothing": false.** Batch 5 waits for CI since 11:46; no `level:` scene opens on `main` (BG-480); the
   windowless test player finds no menu (BG-492). Corrected.

`m1.py` on batch 6: true (session log).

## 3. Design rules

- No game name in `superfargoth/` code (44,808 added lines grepped; only source citations). No name lists in new Rust.
- **Movement on without a switch, unseen:** body blocking, and `slide_off` (`sf_controller/src/mover.rs`, on `main`;
  flagged at 02:15, still none). BG-493, BG-494.
- **A patch on the case:** `level-archery` sets `ai.flight.enabled` so its witness stays peaceful; in the game a `freeze`
  witness still fights (BG-491, `sf_crime_bevy/src/pursuit.rs:270`).

## The 02:15 audit, audited

Its bench ran at 02:35; the trace it named next is not started, and the plan's path to the tool was wrong (it is
`bevyrrowind/tools/trace_critpath.py`).

## 4. Next

Frame time, cheapest first:

1. **One `profiling` build of batch 6, walk and standing, High and Medium, against `perf.md:8`**, before it merges. Ten
   minutes of bench: what 100,000 lines cost.
2. **One traced walk (P12).** 11 ms of main thread have no name; until then Medium cannot be met.
3. Sky light at a quarter (-0.65 ms), fewer steps (-0.29), hex tiling off (-0.13): live toggles for the owner's eyes.
4. What the transmissive pass draws over the river (1.84 ms).

Features: after batch 6 merges, play milestones 3, 4 and 5 once each (die and reload; loot, sell, level up; steal, get
caught) and fix what breaks before batch 7's new things.

Stop: sessions that only wait for CI; new default-on behaviour nobody saw in the game; a level switch that hides a rule's fault.
