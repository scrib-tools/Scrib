# Night audit 06:26, 2026-12-25

Read-only, 2ce781fb2 to b6fc5f345 (`trial/ui2`), six working sessions (03:59 to 06:19, 22.6 dollars), and
`origin/claude/ui` up to 43b742088.

**Verdict.** The relay did what the last audit asked, and its claims hold. The frame rate did not move, the cost of
the interface pass is not measured, and the night's one speed finding was read wrongly.

## 1. Progress or drift

- **Real:** `all_screens.py`, `hits.py`, `sitting.py`, `second.py`. The first honest milestone 4 run: New Game, first
  smuggler (lost, lost, won), the job, 100 gold, a shield bought with it, back to the cave (`target/night/m4-ui2.txt`).
- **No drift:** the lanes build, the relay plays and reports faults: the owner's order of 02:40.
- **Waste:** six sessions ended "at the context limit" after 13 to 34 minutes. BG-566 stood in the report as a
  fault for twenty minutes: the script stood side-on.

## 2. Claims checked

1. **"No system grew since batch 8: nothing to fix" (O.2): the first half is true, the second is not.** The ledger's
   "PostUpdate 7.16 to 4.94" is a labelling artifact: batch 8's file counts render systems (`dlss_super_resolution`,
   `prepare_views`) under `PostUpdate`. The schedule rows say 6.45 to 6.54 ms, `Update` 4.32 to 3.84, fixed step 3.47
   to 2.67. But the same file shows what BG-565 is: 1,640 system runs per frame. In `PostUpdate` 637 of 678 systems
   take under 0.02 ms each and 1.1 ms together; each schedule costs 1.1 to 2.1 ms more than the sum of its systems
   (timer on, so inflated). `mw_rpg_bevy` runs 179 systems per frame on a street (0.47 ms), `mw_walkers_bevy` 106
   (0.71). The cost is the count (`target/night/times_b18.tsv`).
2. **"The second smuggler falls at the first try": true, once, from a save, no console** (`second.txt`). The whole run
   ends at "melar baram is there" with no result. `m4.py:164` prints "PASS, without lessons and level-up";
   ROADMAP:154 asks for both. A green `m4.py` is not milestone 4.
3. **"Every screen, the hits and the five levels run, no log error": true** (session logs). Two things inside it are
   not small. `level-sun-turn` and `level-first-person` open as a flying view without a body; the sitting list now
   tells the owner to press F11 (BG-569). At the standing dummy and the post, four of four swings of the script
   missed sideways by 0.2 to 0.8 m (`hits2.txt:18-25`): script or game, nobody said.

## 3. Design rules

`claude/ui` grepped: no game name under `superfargoth/`, no `include_str!`, no name list in Rust. Literal pixel
sizes in `sf_ui_screens` fell from 203 to 99. The flipped defaults (theme `quiet`, flinch, lean, hit effects) are the
owner's order (`UI-PASS.md:12,82-83`). **Breach of "off until its cost is measured": none has a frame number**; the
first is planned after 13:30.

## 4. Next

Frame time:
1. The owner's two looks at the sitting: Medium 0.75 ms, High 0.95.
2. Before noon: one `profiling` build of the interface branch, Medium walk and standing against `x18`, two runs.
3. The slowest 1 % is the larger miss (17.2 against 13.3 ms; the typical frame misses by 0.9) and no row names its
   cause. Read the spikes of `w41_mw1`.
4. After V1: one run condition per state for the dialogue, script and service systems, measured with `ab`.

Player:
1. `m4.py` whole from New Game, with lessons and a level bought from earned gold.
2. A body in the two sitting levels without a key (BG-569).
3. The steps no foe can plan over (BG-568): any game has loose steps.

Stop: waiting for a word to build; a local trial build merges nothing. Reading pictures after a PASS.
