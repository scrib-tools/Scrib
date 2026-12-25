# Night audit 21:25, 2026-12-25

Read-only, 77c57874c to 009f85dfc (`claude/after`): six working sessions (18:17 to 21:21, 25 dollars), 384 commits
with the lanes'.

**Verdict.** The owner has been playing the fourth build since 21:16: the first real look at today's work. `main` is
not what the report said: one test is red in its own run. The frame rate has no number for the fourth audit in a row.

## 1. Progress or drift

- **Real:** batch 20 is on `main` (#44, 20:03). Builds three and four exist; the owner started the fourth
  (`target\night\ow18\bevyrrowind.exe`). Three repairs are written and in the last batch: Morrowind's walk
  distances out of the framework (BG-582, bb59f5dd0), old game data prepared again (BG-590), scripts' dice (BG-593).
  CI alone compiled them.
- **Not yet progress:** 17,500 lines in 633 files in three hours, 11,500 of them engine code; 39 commits say "WIP" or
  "not compiled". All behind switches, each place opened once for a minute, nothing played.
- **Drift, order:** the coordinator said "no new features" at 19:13. Lanes went on until 21:04, with a new save shape
  for crime (5cef791f6, 20:54) that no batch holds.
- **No new drift in speed:** no system was added behind `app.idle.rest`. Its default is still on
  (`sf_tunables_bevy/src/rest.rs:13`) and still unmeasured (BG-591).

## 2. Claims checked

1. **"Version 20 is on `main`, every test green": false of `main`.** The run before the merge was green (51777700906,
   9e70b111e). `main`'s own run 51789308755 (dace80b05) failed test (0): `sf_net_bevy/src/tests.rs:263`, two test
   programs sharing a port. The repair (ebc325416) is in `ci/after26` only. BG-598; report corrected.
2. **"The fourth build is ready, a script opened its menu without an error": true.** `ow18_after.txt`: `menu ow18
   started=1 34 s errors=0`; seven places, 56 to 62 s each, `errors=0`. It was built with the line the report gives
   for going on alone (`ow18.sh`).
   The owner's game holds 7.3 GB after five minutes (`owner-mem-1225-211620.tsv`): the memory run of BG-574 is
   writing itself.
3. **"The last version is due about 22:35": true, and not the "everything" the owner ordered.** It is 510 commits and
   26,700 lines over `main`, with one try left. Outside it: 17 side branches with code (forest 3,074 lines, call-outs
   1,043, water below 937) and 1,636 lines on `claude/after` since 20:10. The report
   now says so.

## 3. Design rules

- No Morrowind name in the new engine code, no content `include_str!`, new switches off.
- **Breach:** 447c34408 switches step, event and impact sounds on in the game (`base/records/tunables.ron`). The owner
  picked the files; nobody heard them in the game. In no build yet: off again before a batch takes it.
- **Key not checked free:** H whistles (`mw_controls_bevy/src/lib.rs:237`) and switches cloth with the developer keys
  on (`mw_actors_bevy/src/actors.rs:219`). BG-599.
- Saves are reviewed before `main` (rule): the crime save shape has had no review.

## 4. Next

Tonight, in this order:
1. Nothing on the laptop while the owner plays. One background watch of run 51797408628.
2. Red at 22:35: no new 85-minute run of 26,700 lines. Put ebc325416 on `main` alone, so `main` ends green, and say
   what stayed out.
3. When the owner stops: their words into the sitting list, the memory curve into BG-574, then the two walks with
   `ab app.idle.rest` (six minutes, owed since 18:25).

Cheapest frame wins, unchanged: the four looks (0.75 ms Medium, 0.95 High), a cap on textures per frame.

Most valuable for a player: whatever the owner says after this play; gold for lessons; BG-590 tried once.

Stop: lane features after a cut; sounds on by default; new rows on the sitting list (128 against eight).
