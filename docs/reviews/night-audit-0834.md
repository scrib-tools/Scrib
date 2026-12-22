# Night audit 08:34, 2026-12-22

Fourth step-back, read-only, on 2168544f to b207eb0f. Evidence: code, ledger, `target/night/shots`, session logs.

**Verdict.** Features: real progress, crime and casting ran in the game. Frame rate: three sessions bought 0.33 ms of one
GPU pass, inside the frame's noise, and the walk, where the processor is the limit, was not touched. Those are the reeds
the owner fears; the plan and the last two audits sent the sessions there.

## 1. Progress or drift

- **Real, for a player:** a hit or a harmful spell on a townsperson is answered and reported (40d7789e); a guard arrests,
  and pay, jail and resist ran in the game (ec926734). Touch spells land on people who are not fighting (485493bf).
- **Frame rate:** `atmos_translucent_media` 0.72 to 0.39 ms (b207eb0f). High at 1440p: 17.37 against 17.66 ms, noise 0.5,
  floor 16.7.
- **Drift:** b2191e12, 213 lines for 0.1 ms, reworked 90 minutes later. Four water arms for 0.3 of 1.23 ms. A spec for
  character creation, no screen.
- **Not looked at:** the walk. Main thread 11.38 ms, fixed step 2.02 (budget 1.0), `c9_1080`. frame-budget.md §8 rows 4
  and 5 name the first step.

## 2. Claims checked

1. **"Crimes now have consequences": true as worded; the plan's "done" is not.** The chain crime, guard comes, arrest
   never ran: the session tried, the player died, and the bounty was then set by console. Theft and murder ran in no game.
   `tests_witness.rs:69` builds its own people: no test shows that a real guard gets `LawEnforcer`.
2. **"Pictures at the Ghostfence differ no more than...": the pictures show no fence.** Far (shots q1 to q4): lost in fog.
   Near (r1 to r3): the player stands between rocks. The claim holds by construction (the pass runs after the opaque
   pass, before the transparent one, `render.rs:65`, and its twin test), not by a picture. BG-379, BG-380.
3. **"0.72 to 0.39 ms": true** (`p4b3_1440`, two runs per arm). "2.2 ms slower than 14 December" is now 2.0.

## 3. Design rules

- No game logic entered `superfargoth/`; pursuit tunables are declared, bound and in the catalog. CI green up to 40d7789e.
- **A scaffold on in the game:** a townsperson's report arrives after 20 s and nobody walks (`pursuit.rs:352`): named,
  but against "no action without animation". BG-381.
- **One player only:** `witness.rs:111`, `:280` read `PlayerId::HOST`; `harm.rs:61` blames the first `PlayerBody`. BG-382.
- BG-362 (lock tools in Rust) still open.

## The audits, audited

05:10 and 06:23 each said two more rows would bring High under its floor: both wrong. All three ignored the walk.

## 4. Next

The default character has 5 in every skill and dies in four seconds: every run tonight needed `sethealth 5000`.

Features:

1. A quick-start character as a data file (race, class, sign), used when nothing was chosen: slice 1 of character
   creation, with a visible end. Then the screen.
2. One run of theft in front of a guard, no console bounty. Then BG-378.
3. Flying spells.

Frame time, cheapest first:

1. The three foam arms (minutes). Under 0.3 ms: close BG-358 as unexplained.
2. `ab gi.sky.resolution_divisor 2,4` at 1440p (-0.60 ms on 12-14): it alone brings High to the floor. A look change: it
   stays off, its number goes in the report.
3. The walk: lamp shadows off against on (BG-356).
4. Groundcover reconcile on a ring change, not every frame (`sf_groundcover_bevy/src/residency.rs:16`; -0.5 to -1.4 ms
   main, an estimate).
5. `atmosphere_luts` in slices (0.37 ms).

Stop: GPU cuts under 0.3 ms on the standing view; specs before character creation is on screen; audits after single fixes.
