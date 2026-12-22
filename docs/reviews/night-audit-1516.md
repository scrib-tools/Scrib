# Night audit 15:16, 2026-12-22

Sixth step-back, read-only, on 310c749f to 681c8e24. Evidence: code, `target/night/m1a..e.txt`, the scout's briefs, CI.

**Verdict.** The player side had its best block: the game is started, left and found again by a script. The frame side has
measured nothing since 11:00 and wrote three speed changes blind: optimising without numbers.

## 1. Progress or drift

- **Real, for a player:** milestone 1 plays itself (`m1.py`); kills reach the quests and the save (57377ca9, reviewed);
  notes open (38ec5271); a start weapon (24efe8b1).
- **Frame rate: nothing.** High at 1440p is still 17.37 ms (floor 16.7). 5fccdc8b, d99acd08 and cfef37af are 235 lines of
  shader and render code, on by default, each "Not measured yet". 5fccdc8b patches BG-358, whose cause no run isolated.
- **Breadth:** seven lane merges took the builder's time; none was seen running (G4b). The weapon class table changes
  nothing yet: every type plays `sword_1h` (`weapon_classes.ron:10`).
- **Process:** the bench block stood first for four hours while the owner used the machine. `m1.py`, the milestone's
  regression run, is untracked.

## 2. Claims checked

1. **"Milestone 1 plays itself, twice in a row": true.** Runs d and e pass (14:38 to 14:41), b and c stopped on a
   tutorial box; no console; the exit save is written. Limits: the default character, the dev exe, no frame rate, so
   by its own rule the milestone is not done.
2. **"Deaths are counted; the rat hunt pays": true in code, not in the game.** The test writes `CharacterDied` itself
   (`mw_rpg_bevy/src/dialogue.rs:1964`) and returns early without the install, so CI proves nothing. No rat has died in a
   run.
3. **"Three speed changes, same picture": unproven both ways,** and said so. The same report said "not yet: a start
   weapon" beside "You start armed": corrected.

Wrong plan rows, removed: P8 (the scout answered it: no culprit, under 0.3 ms) and P4c (closed).

## 3. Design rules

- No game name entered `superfargoth/` (diff grepped). `magic.bolt.enabled` and `mw.combat.weapon_damage.enabled` are
  off (`bolts.rs:68`, `modern.rs:97`). Save changes were reviewed.
- **Content in Rust:** `reading.rs:38` defines its screen record in a Rust string, as `map_ui.rs:61`,
  `character_sheet.rs:31`, `chargen_screen.rs:36` did today: 20 sites. No screen can be added by saving a file. BG-401.
- **On without a number, two without an off value:** the water reads and the cliff rock skip cannot be compared in one
  launch. BG-402.

## The 10:06 audit, audited

"One bench block before any more features" could not be followed by day and kept a blocked row first. Its lamp shadow
suspect was cleared by a run; its groundcover row was wrong (0.09 ms).

## 4. Next

Frame time, cheapest first:

1. `p0bc.sh` when the machine is free, with `--ab lod.bias=1,0.67` added. The three sky and ground arms summed -1.02 ms on
   12-14: High near 16.35. They change the look: numbers go to the sitting.
2. Same launch: the pass times of the three blind changes. Under 0.1 ms and no switch: revert.
3. Shelter maps in slices (brief `P-stutter-shelter-slices.md`): the only frame row with a shown cause, 29 to 31 of 66 to
   92 slow frames, no look change.
4. Far proxies finer than a pixel (`P-far-triangles.md` step 2): one constant and a 30 s bake, about -0.25 ms on both
   presets, estimated.

Medium misses by 3 ms and no row closes that before the 24th without the owner's eyes.

Features: `m2.py` (the first job), B-152, the script reads, one rat killed in the game, G4b.

Stop: speed code while no bench can run; merging the forest, world and particle lanes before milestone 2 plays; audits on
a timer.
