# Night audit 06:23, 2026-12-22

Third step-back, read-only, on af2bfb2d to f6f307ae. Evidence: code, bench files, `target/night/shots`, CI.

**Verdict.** No over-optimising. The feature side recovered: three features were used in the real game. The frame side
stalled: since the river fix at 03:35, four measurement rounds and no millisecond gained, while two fixes of known
size wait.

## 1. Progress or drift

- **Real, for a player:** locks by roll (on), by hand (off), traps, the walk key: run in the game (shots `d1` to `l4`),
  reach test on real chests and doors (`mw_crime_bevy/src/tests_lock_reach.rs`), CI green on dd974216. Casting on X:
  shots `c2` to `c4` show the cast pose.
- **Real, for later sessions:** the steered game (`.sessions/night/play/`); its first run found BG-367 to BG-370.
- **Frame rate: nothing since 03:35.** High at 1440p is 17.5 to 17.6 ms (floor 16.7; 12-14: 15.38). `p4a_1440`,
  `p4a2_1440` and `trace_1222` each ruled a guess out; the trace measured its own overhead.
  Unbuilt: far media sliced (0.56 to 0.69 ms), `atmosphere_luts` sliced (0.37 ms).
- **Drift:** start spells by skill (f6f307ae). The default player gets none; nobody sees it before character
  creation, which is not started. Same session: 100k tokens read for a plan of flying spells.

## 2. Claims checked

1. **"You can cast your first spells": true, and it is one spell.** Binding `mw_controls_bevy/src/lib.rs:219-220`,
   moves in `base/combat/movesets/sword_1h.ron`, release to request in `mw_rpg_bevy/src/cast/readied.rs` `cast_on_cue`.
   Without the console the player owns its race power only: no creation, no spell merchant. A touch spell on an NPC was
   never run.
2. **"Locks, traps and walk work in the game": true.**
3. **"BG-364: left are shader code changes, not settings; bisect with exes": not shown.** Four settings were tried.
   Water switches on in the game and newer than 12-14 were never run: `water.falls` (540f0a63), `water.flow.ripples`
   (577237ab), `water.waterline.soft` (05ebcbef), `water.translucent_fog.enabled`. An `ab` each takes minutes on the
   present exe; a bisect needs a build per step.

The report's "server tests have not passed yet" is out of date: green on ad5b1aa3 and dd974216.

## 3. Design rules

- No game name entered `superfargoth/` (diff grepped). Cast moves are data, cast tunables are in the catalog.
- **On in the game, cost not measured:** locks, walk and casting, against the night's own rule; the fixed step is
  already at 1.55 ms on a budget of 1.0 (frame-budget.md §2). BG-374.
- **Licence:** `mw_effects/src/autocalc.rs` cites OpenMW 5f3aafb; `THIRD_PARTY_NOTICES.md` has no entry. BG-373.
- BG-362 (lock tools in Rust) stays open: `mw_crime_bevy/src/lib.rs:187-188`.

## The 05:10 audit, audited

Its feature orders worked. Its "the first two bring High to about 15.7" assumed the transmissive growth was the river
meshes: they are 0.23 of 1.23 ms. Its plan named no fix.

## 4. Next

Frame time, cheapest first:

1. One `balmora_walk` run, 1080p High, against `fb2b_1080_20261222` (12.81 ms, main thread 11.35): the cost of
   tonight's features.
2. BG-358: `ab` the four water switches at 1440p, standing; the pass time is the evidence (1.86 ms, budget 0.4).
3. Build the far media slice (P4b2). 2 and 3 together can put High under its floor.
4. Lamp shadows off against on, on the walk (BG-356). Then `atmosphere_luts`.

Features: a touch spell on an NPC in the game; then the smallest character creation (race, class, sign from lists, the
game starts from it): it makes the start spells visible and gives casting something to cast. Flying spells after.

Stop: exe bisects before the switches are run; traces; work whose reader is not built (NPC start spells, LW8, LW11c,
LW11d); a P row that ends without a fix while a known fix waits.
