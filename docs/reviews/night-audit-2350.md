# Night audit 23:50, 2026-12-22

Ninth step-back, read-only, on acfebd99e to 1d62036f8.

**Verdict.** Two hours on one rat fight. The player gained enemies that attack on sight and a door that opens. The frame
rate gained one measurement, and that run was not the game: every character was animated at full detail. The walk bench
must not run as scripted.

## 1. Progress or drift

- **Real, for a player:** creatures and bandits attack on sight, seen in the game (677c8d931: OpenMW's rule in
  `mw_walkers_bevy/src/fight_sight.rs`, the generic half in `sf_ai_bevy`); the bedroom door no longer jams (9b3c7da73);
  `ai.near` in the console; milestone 3's first run found BG-435 and BG-436.
- **Frame rate: nothing gained.** One pair of runs since 16:06. P10 is still on by default, unmeasured, since 18:41.
- **Drift:** the bite's damage changed three times in four hours (08d34ec5a, ff6b07806, 1d62036f8) while the two things
  that decide that fight are placeholders: half the swings pass over the rat (BG-434: 10 of 21 landed), and every
  weapon deals a flat 10 (`mw.combat.weapon_damage.enabled` false, `mw_combat/src/modern.rs:98`). The last change
  weakens creatures only; people still hit for 10, so the smuggler kills in 8 s. Balance on a base that will be replaced.
- Seven merges queue for the one builder; the plan and the report were both over their size.

## 2. Claims checked

1. **"High 17.3 ms, Medium 13.9 at 1440p, 23:26": the medians are real, the run is not the game.** The full-screen mode
   adds a 2D camera of order 1 (`mw_exterior_bevy/src/exterior.rs:1314`). `select_tiers` takes the highest-order camera,
   finds no perspective and gives everyone tier A0 (`sf_anim_bevy/src/lib.rs:560-591`). In the run's data: `anim/a0` 356 of
   356 (0 at 22:14), `anim/evaluate_cpu` 0.08 to 3.27 ms, main thread 8.6 to 12.7 ms. The GPU held the frame, so the
   medians agree with 16:06. The walk is the main thread's (12.2 ms mean, p95 15.6, window, 22:14): in this mode it
   would read about 4 ms too slow. BG-437, BG-438.
2. **"Milestone 2 twice, cheated": true, and said** (`m2_40_1.log`, `m2_40_2.log`: 500 health, the owner's order).
3. **"A held guard works, 9 of 9": true.** `guard-39-held.log`: 2.5, 1.2, 3.2 `Held`; bare: 8.8, 3.8 `Unguarded`.
   "Bites of 2 to 6" rests on four bites; the report now says so.

## 3. Design rules

- No game name entered `superfargoth/` code (diff of 56 files grepped, both merges). Impostors and particles are off.
- **On by default, without the owner:** the hit-chance rule (feel; now under "Decisions taken for you") and P10.
- **Engine fault any game has:** BG-437 (a UI camera above the 3D one is common).

## The 21:28 audit, audited

"The bench block takes ten minutes": four tries in two hours gave one pair (GPU busy, focus lost, an old exe on new
records). No audit, this one's predecessors included, read the main-thread columns.

## 4. Next

Frame time, cheapest first:

1. **BG-437:** a few lines (the highest-order *perspective* camera) and a test. Then C27's rest is valid. Without code: the
   window, as at 22:14.
2. Sky light at a quarter size: -0.65 ms measured, High under its floor. A toggle for the owner, nothing to build.
3. The walk: per-system times of `post_update` (5.6 ms) and `update` (3.2) from the csv, before any render-thread work.
4. P10 back to off unless the walk run shows a gain.

Features: swords that reach low enemies (G10), weapon damage on, then judge the fights. The three green merges in one
build and one run.

Stop: damage tuning; the walk bench in the offscreen mode; one merge a session.
