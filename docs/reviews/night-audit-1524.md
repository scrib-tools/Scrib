# Night audit 15:24, 2026-12-24

Read-only, 79a5dc62e to ccf9a858c (`night/batch12`), 123 commits.

**Verdict.** One real find, made by playing: the game got slower the longer it ran. It is repaired. Since then
the relay repairs its own test player's walk, against the owner's order of the 23rd. The hour of play, owed since
11:16, has not run, and the frame table is two batches old.

## 1. Progress or drift

- **Real:** BG-542 and BG-543 (498737804, one line: `worldgen_water.rs:592`). Indoors the game added a copy of the
  river body four times a second, 0.075 ms a frame each: 17 ms became 105 in half an hour. Batch 11 went to `main`
  on a green run (51526067446).
- **Drift:** sessions 69 and 70 (80 minutes) on the windowless test player walking to a door (BG-547), also the
  handoff's first item. `m1.ron:9` and `m3.ron:9` say `travel: Walk`; the format's default is `Jump`
  (`sf_playtest/src/file.rs:40`). The owner, 23rd: walking in quest plays is "a waste of time".
- **Drift:** batch 12 took #17 (37755bf60: doors and debris rest, "no milliseconds measured") two hours after the
  plan forbade such rows.

## 2. Claims checked

1. **"No longer gets slower": true, for nine minutes.** `target/play/m6-1224-131151.tsv`: 16.7 to 19 ms over three
   rounds; batch 10 was at 41 ms by then. The hour itself has not run.
2. **"The test player won the cave fight 3 of 3": true and worth nothing yet.** `target/playtest/m3-1-frames.md`
   step 10: she is dead in 320 and 337 ticks, about five seconds. In a window the same fight was lost 11 of 11 with
   4 swings of 24 landing, and both lock on. One of the two is not the fight a player gets (BG-550). Corrected.
3. **The frame table: true for batch 9, labelled "the version now on main".** `main` is batch 11. Batches 10 to 12
   have no frame number. Corrected.

## 3. Design rules

Diff grepped: no game name added under `superfargoth/`, no `include_str!` of content. The creation windows ported
from OpenMW (`sf_rpg/src/chargen/`) are generic, their questions a record. New looks are off. Two faults:
- **A patch on a shortcut.** BG-543 stopped the copies. The engine still gives every still water body a material of
  its own, uploaded every frame (`sf_water_bevy/src/lib.rs:1441`): one body here, a hundred lakes elsewhere (BG-549).
- **On by default, unplayed.** Batch 12's themes, HUD edit mode, sizes and setup screen. That screen is the default
  start (`main.rs:1494`) and shows after an update though nothing changed (BG-546). Not to `main` before one start
  without flags reaches the main menu.

## The earlier audit, audited

11:16 called the play's slow frames "a test build beside it, no fault of the game". They were BG-542. Its order to play the hour found the bug.

## 4. Next

Frame time. Nothing cheap is left without the owner. Medium standing is 12.68 against 11.1; hex tiling off and sky
divisor 4 give about 0.75 ms if they add (never measured together), and both change the picture. The real levers
are engineer work after V1: the copy to the render thread stops both threads (1.3 ms, no gauge), submit takes
2.73 ms for 51 buffers, `PostUpdate` 6.45 ms with no named row over 0.60. Until then: numbers for the V1 build.

Player, in order: batch 12 played once, then merged; the hour on it; milestone 4 with earned gold (`m4.py`, never
run); the owner's choice on the lean; batch 13 with melee, only lanes that show something.

Stop: the test player's walking; lanes without a visible thing or a number; fight runs before BG-550 is answered;
audits before the hour has run.
