# Night audit 18:19, 2026-12-22

Seventh step-back, read-only, on 9d971856 to 9960f17e. Evidence: code, `target/play/scratch/m2full*.log`, `perf.md`, CI.

**Verdict.** The best three hours for a player so far: a first job played in the real game, six bugs found by playing. The frame
rate got one honest measurement and no work. Three lanes were merged at once, unseen and unverified.

## 1. Progress or drift

- **Real, for a player:** `m2.py` plays New Game, the silt strider, the Fighters Guild, three rats, 100 gold, save, quit, Continue
  (18:04 to 18:12, 46 steps). Playing found and fixed BG-403 to BG-406 and BG-408. This is the method working.
- **Frame rate:** P0 ran (656dc220): High 17.07 ms, floor 16.7. The ground shader showed nothing and was reverted (72778bdb).
  Since 03:40 High went from 17.62 to 17.07 and is still 1.7 ms slower than on 14 December. The walk stutter, diagnosed
  at 11:00 with a brief ready, is untouched: its plan row and C18 each waited for the other.
- **Drift:** session 13 merged forest, particles and screens in two minutes (17:46, 13,000 lines) against "one merge a session",
  before milestone 2 had passed once. Their CI run was cancelled by the next push: main has no verdict on them.

## 2. Claims checked

1. **"Milestone 2 played once in one go": true.** The log shows every step; the console is only read (`nav.path`, `drive.py:235`).
   The kills are real: the game's log counted three. The second run failed inside a person (BG-28); the script was patched to step
   back, the game was not.
2. **"The water change helps 0.4 to 0.7 ms": not shown.** Pass times of two launches (transmissive 1.84 to 1.40, velocity 0.42 to
   0.17), no switch; the frame moved 0.3 ms, inside the noise. Report corrected.
3. **"Animals open no doors, walkers step aside" (BG-408): true in code,** ported from OpenMW, game side
   (`mw_walkers_bevy/src/walkers.rs:573`). The jam was not made again in the game; the report says so.

Stale in the report, corrected: "no creature has been killed in a played game", "no new frame rate", three blind speed changes.

## 3. Design rules

- No game name entered `superfargoth/` (diff grepped). New switches are off: `fx.enabled`, `bigworld.canopy.enabled`,
  `bigworld.mesh.enabled`. The magic window's screen is a file (`base/ui/screens.ron:4`): BG-401 was obeyed.
- **Engine gap, BG-418:** what the player aims at is written once per game. BG-405 was fixed in `mw_player_bevy/src/lib.rs:1330`; the
  framework sample has its own aim (`sf_sample/src/usable.rs:104`). A second game writes a third.

## The 15:16 audit, audited

Its row 4 (far proxies, "about -0.25 ms") is dead: `lod.bias` 0.67 measured +0.04.

## 4. Next

Frame time, cheapest first:

1. **No code:** sky light at a quarter size, measured -0.65 ms (17.29 to 16.64): High under its floor. With fewer steps (-0.29) and
   hex tiling off (-0.13) near 16.0. All change the look: three toggles at the sitting, and one joined bench arm before it.
2. **Shelter maps in slices** (P10): 28 ms frames, a third to half of the walk's stutters, no look change.
3. The walk at 1440p has never been measured. Four runs on the bench routes stand for both milestones' frame rate.

Medium misses by 3 ms; nothing closes that before the 24th without the owner's eyes. Transmissive is 1.0 ms over its line; eight switches
did not find why.

Features: BG-28 (walking through people), footsteps (BG-317, diagnosed), the damaged save fallback (G6d), beds (G2c), then one
look at everything merged (G4b).

Stop: several merges a session; merges without a CI verdict; any tool to bench the scripted run.
